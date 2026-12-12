//! End-to-end GPU integration tests for the wgpu RenderingDevice FFI.
//!
//! These run against a real Vulkan backend (lavapipe in CI): the device is
//! initialized headless through the same `gdx_rd_*` C ABI the C++ driver
//! calls, command streams are encoded exactly like
//! `godot/drivers/wgpu_rd/rendering_device_wgpu.cpp` records them, and the
//! rendered pixels / computed buffer contents are verified through the FFI
//! readback functions.
//!
//! The device is a process-wide singleton, so every test takes a global
//! mutex and init happens once.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use gdx_ffi::commands::{
    CMD_BIND_COMPUTE_PIPELINE, CMD_BIND_RENDER_PIPELINE, CMD_BIND_UNIFORM_SET,
    CMD_BIND_VERTEX_ARRAY, CMD_COMPUTE_DISPATCH, CMD_DRAW, CMD_SET_PUSH_CONSTANT,
};
use gdx_ffi::consts::*;

// Data format ids mirroring `RenderingDevice::DataFormat` (kept numeric to
// match how the C++ driver passes them).
const DATA_FORMAT_R8G8B8A8_UNORM: u32 = 36;
const DATA_FORMAT_R32G32_SFLOAT: u32 = 102;
// Sentinel for "no depth attachment" in `gdx_rd_fb_format_create`.
const NO_DEPTH: u32 = 0xFFFF_FFFF;

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("fixture {}: {e}", path.display()))
}

fn put_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// Encode one command: u16 opcode + u16 payload size + payload, matching the
/// C++ stream writer.
fn cmd(op: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    put_u16(&mut out, op);
    put_u16(&mut out, payload.len() as u16);
    out.extend_from_slice(payload);
    out
}

/// Push constant payload: vec2 offset in one command.
fn push_vec2(x: f32, y: f32) -> Vec<u8> {
    let mut p = Vec::new();
    put_f32(&mut p, x);
    put_f32(&mut p, y);
    p
}

/// Draw command payload: (use_indices, instances, procedural_vertices).
fn draw_payload() -> Vec<u8> {
    let mut p = Vec::new();
    put_u32(&mut p, 0);
    put_u32(&mut p, 1);
    put_u32(&mut p, 0);
    p
}

fn device_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    let lock = LOCK.get_or_init(|| Mutex::new(()));
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

fn sink(msg: &str) {
    eprintln!("[gdx] {msg}");
}

fn ensure_init() {
    static INIT: OnceLock<()> = OnceLock::new();
    INIT.get_or_init(|| {
        gdx_core::install_log_sink(sink as fn(&str));
        let rc = gdx_ffi::gdx_rd_init(PLATFORM_HEADLESS, std::ptr::null_mut(), 64, 64);
        assert_eq!(
            rc, 0,
            "headless Vulkan init failed (is lavapipe/Icd available?)"
        );
        assert_eq!(gdx_ffi::gdx_rd_begin_frame(), 0);
        assert_eq!(gdx_ffi::gdx_rd_end_frame(), 0);
        assert_eq!(gdx_ffi::gdx_rd_swap_buffers(), 0);
        assert_eq!(gdx_ffi::gdx_rd_sync(), 0);
    });
}

struct RenderTarget {
    texture: u64,
    fb_format: u64,
    framebuffer: u64,
    size: usize,
}

fn create_render_target(id_base: u64, w: u32, h: u32) -> RenderTarget {
    let tf = FfiTextureFormat {
        width: w,
        height: h,
        depth: 1,
        layers: 1,
        mipmaps: 1,
        format: DATA_FORMAT_R8G8B8A8_UNORM,
        texture_type: TEXTURE_2D,
        samples: TEXTURE_SAMPLES_1,
        usage_bits: texture_usage::SAMPLING
            | texture_usage::COLOR_ATTACHMENT
            | texture_usage::COPY_SRC,
    };
    assert_eq!(
        gdx_ffi::gdx_rd_texture_create(id_base, &tf, std::ptr::null(), 0),
        0
    );
    let att = FfiAttachmentFormat {
        format: DATA_FORMAT_R8G8B8A8_UNORM,
        samples: TEXTURE_SAMPLES_1,
        usage_flags: texture_usage::COLOR_ATTACHMENT,
    };
    assert_eq!(
        gdx_ffi::gdx_rd_fb_format_create(id_base + 1, &att, 1, NO_DEPTH),
        0
    );
    assert_eq!(
        gdx_ffi::gdx_rd_fb_create(id_base + 2, id_base + 1, &id_base, 1),
        0
    );
    RenderTarget {
        texture: id_base,
        fb_format: id_base + 1,
        framebuffer: id_base + 2,
        size: (w * h * 4) as usize,
    }
}

fn read_texture(id: u64, out: &mut [u8]) {
    assert_eq!(
        gdx_ffi::gdx_rd_texture_get_data(id, 0, 0, out.as_mut_ptr(), out.len()),
        0
    );
}

#[test]
fn triangle_render_readback() {
    let _guard = device_lock();
    ensure_init();

    let (w, h) = (64u32, 64u32);
    let rt = create_render_target(100, w, h);

    // Vertex format: location 0, vec2 positions, 8-byte stride.
    let attr = FfiVertexAttribute {
        location: 0,
        offset: 0,
        format: DATA_FORMAT_R32G32_SFLOAT,
        stride: 8,
    };
    assert_eq!(gdx_ffi::gdx_rd_vertex_format_create(110, &attr, 1), 0);

    // Full-screen triangle covering NDC.
    let verts: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
    let vert_bytes: Vec<u8> = verts.iter().flat_map(|f| f.to_le_bytes()).collect();
    assert_eq!(
        gdx_ffi::gdx_rd_buffer_create(
            111,
            vert_bytes.len() as u64,
            buffer_usage::VERTEX,
            vert_bytes.as_ptr(),
            vert_bytes.len()
        ),
        0
    );
    assert_eq!(
        gdx_ffi::gdx_rd_vertex_array_create(112, 110, &111, &0, 1),
        0
    );

    // Shader from SPIR-V fixtures.
    let vert = fixture("tri.vert.spv");
    let frag = fixture("tri.frag.spv");
    let stages = [
        FfiStageSpirv {
            stage: SHADER_STAGE_VERTEX,
            data: vert.as_ptr(),
            size: vert.len(),
        },
        FfiStageSpirv {
            stage: SHADER_STAGE_FRAGMENT,
            data: frag.as_ptr(),
            size: frag.len(),
        },
    ];
    assert_eq!(gdx_ffi::gdx_rd_shader_create(113, stages.as_ptr(), 2), 0);

    // Render pipeline.
    let blend = FfiColorBlendAttachment::default();
    let desc = FfiRenderPipelineDesc {
        shader_id: 113,
        framebuffer_format: rt.fb_format,
        vertex_format: 110,
        render_primitive: RENDER_PRIMITIVE_TRIANGLES,
        line_width: 1.0,
        polygon_cull_mode: CULL_MODE_NONE,
        front_face: POLYGON_FRONT_FACE_COUNTER_CLOCKWISE,
        attachment_count: 1,
        ..unsafe { std::mem::zeroed() }
    };
    assert_eq!(
        gdx_ffi::gdx_rd_render_pipeline_create(114, &desc, &blend, std::ptr::null(), 0),
        0
    );

    // Draw stream: bind pipeline, push constant offset (0,0), bind vertex
    // array, draw 3 vertices.
    let mut stream = Vec::new();
    stream.extend(cmd(CMD_BIND_RENDER_PIPELINE, &114u64.to_le_bytes()));
    stream.extend(cmd(CMD_SET_PUSH_CONSTANT, &push_vec2(0.0, 0.0)));
    stream.extend(cmd(CMD_BIND_VERTEX_ARRAY, &112u64.to_le_bytes()));
    stream.extend(cmd(CMD_DRAW, &draw_payload()));

    let params = FfiDrawListParams {
        fb_id: rt.framebuffer,
        color_action: INITIAL_ACTION_CLEAR,
        color_final: FINAL_ACTION_READ,
        depth_initial: 0,
        depth_final: 0,
        clear_colors: [[0.0, 0.0, 0.0, 1.0]; 8],
        clear_depth: 1.0,
        clear_stencil: 0,
    };
    assert_eq!(gdx_ffi::gdx_rd_begin_frame(), 0);
    assert_eq!(
        gdx_ffi::gdx_rd_draw_list_execute(&params, stream.as_ptr(), stream.len()),
        0
    );
    assert_eq!(gdx_ffi::gdx_rd_end_frame(), 0);
    assert_eq!(gdx_ffi::gdx_rd_sync(), 0);

    let mut pixels = vec![0u8; rt.size];
    read_texture(rt.texture, &mut pixels);

    // Center pixel: NDC (0,0) -> color (0.5, 0.5, 0.5, 1.0).
    let center = |px: &Vec<u8>| {
        let i = (32 * 64 + 32) * 4;
        (px[i], px[i + 1], px[i + 2], px[i + 3])
    };
    let c = center(&pixels);
    assert!(
        (c.0 as i32 - 128).abs() <= 2
            && (c.1 as i32 - 128).abs() <= 2
            && (c.2 as i32 - 128).abs() <= 2,
        "expected ~128 grey center, got {c:?}"
    );
    assert_eq!(c.3, 255, "alpha must be opaque");

    // Push constant offset (0,0): left edge middle should be near
    // (2, 128, 128, 255).
    let li = (32 * 64) * 4;
    let l = (pixels[li], pixels[li + 1], pixels[li + 2], pixels[li + 3]);
    assert!(
        l.0 <= 8 && (l.1 as i32 - 128).abs() <= 4 && (l.2 as i32 - 128).abs() <= 4,
        "unexpected left-edge pixel {l:?}"
    );
}

#[test]
fn compute_dispatch_readback() {
    let _guard = device_lock();
    ensure_init();

    // Storage buffer of 128 floats.
    let count = 128usize;
    let zeros = vec![0u8; count * 4];
    let usage = buffer_usage::STORAGE | buffer_usage::COPY_SRC | buffer_usage::COPY_DST;
    assert_eq!(
        gdx_ffi::gdx_rd_buffer_create(200, zeros.len() as u64, usage, zeros.as_ptr(), zeros.len()),
        0
    );
    let entry = FfiUniformEntry {
        uniform_type: UNIFORM_TYPE_STORAGE_BUFFER,
        binding: 0,
        id: 200,
        id_aux: 0,
        array_size: 1,
    };
    assert_eq!(gdx_ffi::gdx_rd_uniform_set_create(201, &entry, 1), 0);

    let src = fixture("comp.comp.spv");
    let stage = FfiStageSpirv {
        stage: SHADER_STAGE_COMPUTE,
        data: src.as_ptr(),
        size: src.len(),
    };
    assert_eq!(gdx_ffi::gdx_rd_shader_create(202, &stage, 1), 0);
    assert_eq!(
        gdx_ffi::gdx_rd_compute_pipeline_create(203, 202, std::ptr::null(), 0),
        0
    );

    // Stream: pipeline, uniform set 0, push constant = 7, dispatch (2,1,1).
    let mut stream = Vec::new();
    stream.extend(cmd(CMD_BIND_COMPUTE_PIPELINE, &203u64.to_le_bytes()));
    {
        let mut p = Vec::new();
        put_u32(&mut p, 0);
        put_u64(&mut p, 201);
        stream.extend(cmd(CMD_BIND_UNIFORM_SET, &p));
    }
    stream.extend(cmd(CMD_SET_PUSH_CONSTANT, &7u32.to_le_bytes()));
    {
        let mut p = Vec::new();
        put_u32(&mut p, 2);
        put_u32(&mut p, 1);
        put_u32(&mut p, 1);
        stream.extend(cmd(CMD_COMPUTE_DISPATCH, &p));
    }

    assert_eq!(gdx_ffi::gdx_rd_begin_frame(), 0);
    assert_eq!(
        gdx_ffi::gdx_rd_compute_list_execute(stream.as_ptr(), stream.len()),
        0
    );
    assert_eq!(gdx_ffi::gdx_rd_end_frame(), 0);
    assert_eq!(gdx_ffi::gdx_rd_sync(), 0);

    let mut out = vec![0u8; count * 4];
    assert_eq!(
        gdx_ffi::gdx_rd_buffer_get_data(200, out.as_mut_ptr(), out.len()),
        0
    );
    let floats: Vec<f32> = out
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    for (i, v) in floats.iter().enumerate() {
        assert_eq!(*v, 7.0 + i as f32, "value {i} wrong");
    }
}

#[test]
fn texture_sampling_readback() {
    let _guard = device_lock();
    ensure_init();

    let rt = create_render_target(300, 64, 64);

    // Uniform red 4x4 texture.
    let tex_fmt = FfiTextureFormat {
        width: 4,
        height: 4,
        depth: 1,
        layers: 1,
        mipmaps: 1,
        format: DATA_FORMAT_R8G8B8A8_UNORM,
        texture_type: TEXTURE_2D,
        samples: TEXTURE_SAMPLES_1,
        usage_bits: texture_usage::SAMPLING | texture_usage::COPY_DST,
    };
    let red = [255u8, 0, 0, 255].repeat(16);
    assert_eq!(
        gdx_ffi::gdx_rd_texture_create(310, &tex_fmt, red.as_ptr(), red.len()),
        0
    );

    let st = FfiSamplerState {
        min_filter: SAMPLER_FILTER_LINEAR,
        mag_filter: SAMPLER_FILTER_LINEAR,
        mipmap_filter: SAMPLER_FILTER_NEAREST,
        repeat_u: SAMPLER_REPEAT_MODE_CLAMP_TO_EDGE,
        repeat_v: SAMPLER_REPEAT_MODE_CLAMP_TO_EDGE,
        repeat_w: SAMPLER_REPEAT_MODE_CLAMP_TO_EDGE,
        compare_op: COMPARE_OP_ALWAYS,
        lod_min: 0.0,
        lod_max: 0.0,
    };
    assert_eq!(gdx_ffi::gdx_rd_sampler_create(311, &st), 0);

    let entry = FfiUniformEntry {
        uniform_type: UNIFORM_TYPE_SAMPLER_WITH_TEXTURE,
        binding: 0,
        id: 310,
        id_aux: 311,
        array_size: 1,
    };
    assert_eq!(gdx_ffi::gdx_rd_uniform_set_create(312, &entry, 1), 0);

    // Vertex format + full-screen triangle.
    let attr = FfiVertexAttribute {
        location: 0,
        offset: 0,
        format: DATA_FORMAT_R32G32_SFLOAT,
        stride: 8,
    };
    assert_eq!(gdx_ffi::gdx_rd_vertex_format_create(313, &attr, 1), 0);
    let verts: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];
    let vert_bytes: Vec<u8> = verts.iter().flat_map(|f| f.to_le_bytes()).collect();
    assert_eq!(
        gdx_ffi::gdx_rd_buffer_create(
            314,
            vert_bytes.len() as u64,
            buffer_usage::VERTEX,
            vert_bytes.as_ptr(),
            vert_bytes.len()
        ),
        0
    );
    assert_eq!(
        gdx_ffi::gdx_rd_vertex_array_create(315, 313, &314, &0, 1),
        0
    );

    let vert = fixture("tri.vert.spv");
    let frag = fixture("sampl.frag.spv");
    let stages = [
        FfiStageSpirv {
            stage: SHADER_STAGE_VERTEX,
            data: vert.as_ptr(),
            size: vert.len(),
        },
        FfiStageSpirv {
            stage: SHADER_STAGE_FRAGMENT,
            data: frag.as_ptr(),
            size: frag.len(),
        },
    ];
    assert_eq!(gdx_ffi::gdx_rd_shader_create(316, stages.as_ptr(), 2), 0);

    let blend = FfiColorBlendAttachment::default();
    let desc = FfiRenderPipelineDesc {
        shader_id: 316,
        framebuffer_format: rt.fb_format,
        vertex_format: 313,
        render_primitive: RENDER_PRIMITIVE_TRIANGLES,
        line_width: 1.0,
        polygon_cull_mode: CULL_MODE_NONE,
        front_face: POLYGON_FRONT_FACE_COUNTER_CLOCKWISE,
        attachment_count: 1,
        ..unsafe { std::mem::zeroed() }
    };
    assert_eq!(
        gdx_ffi::gdx_rd_render_pipeline_create(317, &desc, &blend, std::ptr::null(), 0),
        0
    );

    let mut stream = Vec::new();
    stream.extend(cmd(CMD_BIND_RENDER_PIPELINE, &317u64.to_le_bytes()));
    stream.extend(cmd(CMD_SET_PUSH_CONSTANT, &push_vec2(0.0, 0.0)));
    {
        let mut p = Vec::new();
        put_u32(&mut p, 0);
        put_u64(&mut p, 312);
        stream.extend(cmd(CMD_BIND_UNIFORM_SET, &p));
    }
    stream.extend(cmd(CMD_BIND_VERTEX_ARRAY, &315u64.to_le_bytes()));
    stream.extend(cmd(CMD_DRAW, &draw_payload()));

    let params = FfiDrawListParams {
        fb_id: rt.framebuffer,
        color_action: INITIAL_ACTION_CLEAR,
        color_final: FINAL_ACTION_READ,
        depth_initial: 0,
        depth_final: 0,
        clear_colors: [[0.0, 0.0, 1.0, 1.0]; 8],
        clear_depth: 1.0,
        clear_stencil: 0,
    };
    assert_eq!(gdx_ffi::gdx_rd_begin_frame(), 0);
    assert_eq!(
        gdx_ffi::gdx_rd_draw_list_execute(&params, stream.as_ptr(), stream.len()),
        0
    );
    assert_eq!(gdx_ffi::gdx_rd_end_frame(), 0);
    assert_eq!(gdx_ffi::gdx_rd_sync(), 0);

    let mut pixels = vec![0u8; rt.size];
    read_texture(rt.texture, &mut pixels);
    // Every pixel must be the sampled red, not the blue clear color.
    for (i, chunk) in pixels.as_chunks::<4>().0.iter().enumerate() {
        assert!(
            chunk[0] > 250 && chunk[1] == 0 && chunk[2] == 0,
            "pixel {i} not red: {chunk:?}"
        );
    }
}

#[test]
fn push_constant_offset_moves_triangle() {
    let _guard = device_lock();
    ensure_init();

    let rt = create_render_target(400, 64, 64);

    let attr = FfiVertexAttribute {
        location: 0,
        offset: 0,
        format: DATA_FORMAT_R32G32_SFLOAT,
        stride: 8,
    };
    assert_eq!(gdx_ffi::gdx_rd_vertex_format_create(410, &attr, 1), 0);

    // Small triangle around NDC origin: (-.1,-.1), (.1,-.1), (.0,.1).
    let verts: [f32; 6] = [-0.1, -0.1, 0.1, -0.1, 0.0, 0.1];
    let vert_bytes: Vec<u8> = verts.iter().flat_map(|f| f.to_le_bytes()).collect();
    assert_eq!(
        gdx_ffi::gdx_rd_buffer_create(
            411,
            vert_bytes.len() as u64,
            buffer_usage::VERTEX,
            vert_bytes.as_ptr(),
            vert_bytes.len()
        ),
        0
    );
    assert_eq!(
        gdx_ffi::gdx_rd_vertex_array_create(412, 410, &411, &0, 1),
        0
    );

    let vert = fixture("tri.vert.spv");
    let frag = fixture("tri.frag.spv");
    let stages = [
        FfiStageSpirv {
            stage: SHADER_STAGE_VERTEX,
            data: vert.as_ptr(),
            size: vert.len(),
        },
        FfiStageSpirv {
            stage: SHADER_STAGE_FRAGMENT,
            data: frag.as_ptr(),
            size: frag.len(),
        },
    ];
    assert_eq!(gdx_ffi::gdx_rd_shader_create(413, stages.as_ptr(), 2), 0);

    let blend = FfiColorBlendAttachment::default();
    let desc = FfiRenderPipelineDesc {
        shader_id: 413,
        framebuffer_format: rt.fb_format,
        vertex_format: 410,
        render_primitive: RENDER_PRIMITIVE_TRIANGLES,
        line_width: 1.0,
        polygon_cull_mode: CULL_MODE_NONE,
        front_face: POLYGON_FRONT_FACE_COUNTER_CLOCKWISE,
        attachment_count: 1,
        ..unsafe { std::mem::zeroed() }
    };
    assert_eq!(
        gdx_ffi::gdx_rd_render_pipeline_create(414, &desc, &blend, std::ptr::null(), 0),
        0
    );

    // Push constant offset (0.5, 0): triangle shifts right by a quarter of
    // the screen. Fragment color = p*0.5+0.5 => centre of moved triangle
    // (~0.5, ~0) has color (~0.75, 0.5, 0.5).
    let mut stream = Vec::new();
    stream.extend(cmd(CMD_BIND_RENDER_PIPELINE, &414u64.to_le_bytes()));
    stream.extend(cmd(CMD_SET_PUSH_CONSTANT, &push_vec2(0.5, 0.0)));
    stream.extend(cmd(CMD_BIND_VERTEX_ARRAY, &412u64.to_le_bytes()));
    stream.extend(cmd(CMD_DRAW, &draw_payload()));

    let params = FfiDrawListParams {
        fb_id: rt.framebuffer,
        color_action: INITIAL_ACTION_CLEAR,
        color_final: FINAL_ACTION_READ,
        depth_initial: 0,
        depth_final: 0,
        clear_colors: [[0.0, 0.0, 0.0, 1.0]; 8],
        clear_depth: 1.0,
        clear_stencil: 0,
    };
    assert_eq!(gdx_ffi::gdx_rd_begin_frame(), 0);
    assert_eq!(
        gdx_ffi::gdx_rd_draw_list_execute(&params, stream.as_ptr(), stream.len()),
        0
    );
    assert_eq!(gdx_ffi::gdx_rd_end_frame(), 0);
    assert_eq!(gdx_ffi::gdx_rd_sync(), 0);

    let mut pixels = vec![0u8; rt.size];
    read_texture(rt.texture, &mut pixels);
    // Pixel at NDC x≈0.5 (px 48), y 32 is inside the shifted triangle.
    let i = (32 * 64 + 48) * 4;
    let p = (pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]);
    assert!(
        (p.0 as i32 - 191).abs() <= 6
            && (p.1 as i32 - 128).abs() <= 6
            && (p.2 as i32 - 128).abs() <= 6,
        "push-constant offset not applied, center pixel {p:?}"
    );
    // Un-shifted center (32) must be background now (triangle is only 12.8px
    // wide; its left edge lands at px ~41).
    let j = (32 * 64 + 16) * 4;
    let q = (pixels[j], pixels[j + 1], pixels[j + 2], pixels[j + 3]);
    assert!(q.0 == 0 && q.1 == 0 && q.2 == 0, "background pixel {q:?}");
}
