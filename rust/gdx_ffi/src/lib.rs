//! gdx_ffi: C ABI surface for the wgpu RenderingDevice consumed by the
//! Godot-side `RenderingDeviceWgpu` driver.
//!
//! Ids are allocated by the C++ side. All functions return 0 on success and
//! non-zero on failure; no panics cross the boundary (panic = abort).
//!
//! C ABI wrappers take raw pointers and validate null explicitly rather than
//! being marked `unsafe`; callers follow the C calling convention.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

pub mod commands;
pub mod consts;
pub mod device;
pub mod formats;
pub mod lists;
pub mod shader;
pub mod spirv_split;

use std::ffi::c_void;
use std::future::Future;
use std::sync::Mutex;

use consts::*;
use device::{device_map_err, GpuDevice};

/// Route a message to the Godot-side log sink installed by the host.
pub fn log(msg: &str) {
    gdx_core::log(msg);
}

static DEVICE: Mutex<Option<GpuDevice>> = Mutex::new(None);

fn with_device<T>(f: impl FnOnce(&mut GpuDevice) -> T, default: T) -> T {
    let Ok(mut guard) = DEVICE.lock() else {
        return default;
    };
    match guard.as_mut() {
        Some(dev) => f(dev),
        None => default,
    }
}

fn with_device_result(f: impl FnOnce(&mut GpuDevice) -> Result<(), u32>) -> u32 {
    with_device(
        |dev| match f(dev) {
            Ok(()) => 0,
            Err(e) => e,
        },
        1,
    )
}

unsafe fn slice<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if ptr.is_null() || len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, len)
    }
}

unsafe fn raw_objects<'a, T: Copy>(ptr: *const T, count: usize) -> &'a [T] {
    if ptr.is_null() || count == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(ptr, count)
    }
}

/// Minimal `block_on` for the adapter request future (ready on the first
/// poll on native backends).
fn block_on<F: Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    unsafe fn noop(_: *const ()) {}
    unsafe fn clone(p: *const ()) -> RawWaker {
        RawWaker::new(p, &VTABLE)
    }
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[no_mangle]
pub extern "C" fn gdx_rd_init(platform: u32, window: *mut c_void, width: u32, height: u32) -> u32 {
    if platform != PLATFORM_ANDROID && platform != PLATFORM_HEADLESS {
        log("wgpu: only the Android and headless platforms are supported");
        return 1;
    }
    let mut guard = match DEVICE.lock() {
        Ok(g) => g,
        Err(_) => return 1,
    };
    if guard.is_some() {
        return 0;
    }

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
        flags: wgpu::InstanceFlags::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        backend_options: wgpu::BackendOptions::from_env_or_default(),
        display: None,
    });

    let surface = if platform == PLATFORM_ANDROID {
        let window_ptr = match std::ptr::NonNull::new(window) {
            Some(p) => p,
            None => {
                log("wgpu: null native window");
                return 1;
            }
        };
        let ndk_handle = raw_window_handle::AndroidNdkWindowHandle::new(window_ptr);
        let surface_target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: None,
            raw_window_handle: raw_window_handle::RawWindowHandle::AndroidNdk(ndk_handle),
        };
        match unsafe { instance.create_surface_unsafe(surface_target) } {
            Ok(s) => Some(s),
            Err(e) => {
                log(&format!("wgpu: surface creation failed: {}", e));
                return 1;
            }
        }
    } else {
        None
    };

    let adapter = match block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface.as_ref(),
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    })) {
        Ok(a) => a,
        Err(e) => {
            log(&format!("wgpu: no adapter: {}", e));
            return 1;
        }
    };

    let adapter_limits = adapter.limits();
    let limits = wgpu::Limits {
        max_immediate_size: adapter_limits.max_immediate_size,
        max_binding_array_elements_per_shader_stage: adapter_limits
            .max_binding_array_elements_per_shader_stage,
        // Godot sets 0..=3 plus the push-constant emulation group 7.
        max_bind_groups: 8,
        ..Default::default()
    };

    // Full Forward+/Mobile feature surface: request every feature the
    // adapter exposes (read/write storage, indirect draws, timestamps,
    // adapter-specific texture formats, ...). Push constants are mandatory.
    // Experimental ray tracing / mesh shader bits are dropped: Godot 4.1.4
    // has no path for them and requesting them requires opt-in experimental
    // device creation.
    let experimental = wgpu::Features::EXPERIMENTAL_RAY_QUERY
        | wgpu::Features::EXPERIMENTAL_RAY_TRACING_PIPELINES
        | wgpu::Features::EXPERIMENTAL_RAY_HIT_VERTEX_RETURN
        | wgpu::Features::EXPERIMENTAL_MESH_SHADER
        | wgpu::Features::EXPERIMENTAL_MESH_SHADER_MULTIVIEW
        | wgpu::Features::EXPERIMENTAL_MESH_SHADER_POINTS
        | wgpu::Features::EXPERIMENTAL_COOPERATIVE_MATRIX;
    let features = adapter.features() - experimental;
    if !features.contains(wgpu::Features::IMMEDIATES) {
        log("wgpu: adapter does not support immediate data (push constants)");
        return 1;
    }

    let (device, queue) = match block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("gdx wgpu device"),
        required_features: features,
        required_limits: limits,
        experimental_features: wgpu::ExperimentalFeatures::default(),
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
    })) {
        Ok(pair) => pair,
        Err(e) => {
            log(&format!("wgpu: device request failed: {}", e));
            return 1;
        }
    };

    let (screen, screen_data_format) = match surface {
        Some(surface) => {
            let screen = device::ScreenState::create(&device, surface, &adapter, width, height);
            let fmt = device::GpuDevice::pick_screen_data_format(screen.config.format);
            (Some(screen), fmt)
        }
        None => (None, 43), // DATA_FORMAT_B8G8R8A8_UNORM default for headless
    };
    let device_limits = device.limits();

    let info = adapter.get_info();
    *guard = Some(GpuDevice {
        instance,
        adapter,
        device,
        queue,
        limits: device_limits,
        textures: Default::default(),
        buffers: Default::default(),
        samplers: Default::default(),
        shaders: Default::default(),
        uniform_sets: Default::default(),
        fb_formats: Default::default(),
        framebuffers: Default::default(),
        vertex_formats: Default::default(),
        vertex_arrays: Default::default(),
        index_arrays: Default::default(),
        render_pipelines: Default::default(),
        compute_pipelines: Default::default(),
        bind_cache: Default::default(),
        pending_staging: Vec::new(),
        screen,
        encoder: None,
        screen_data_format,
        memory_textures: 0,
        memory_buffers: 0,
        device_type: match info.device_type {
            wgpu::DeviceType::IntegratedGpu => DEVICE_TYPE_INTEGRATED_GPU,
            wgpu::DeviceType::DiscreteGpu => DEVICE_TYPE_DISCRETE_GPU,
            wgpu::DeviceType::VirtualGpu => DEVICE_TYPE_VIRTUAL_GPU,
            wgpu::DeviceType::Cpu => DEVICE_TYPE_CPU,
            wgpu::DeviceType::Other => DEVICE_TYPE_OTHER,
        },
        device_name: if info.name.is_empty() {
            "wgpu adapter".to_string()
        } else {
            info.name
        },
    });
    log(&format!(
        "wgpu RD initialized: {} ({:?})",
        guard.as_ref().unwrap().device_name,
        info.backend
    ));
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_destroy() {
    if let Ok(mut guard) = DEVICE.lock() {
        *guard = None;
    }
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_limit(index: u32) -> u64 {
    with_device(
        |dev| {
            let l = &dev.limits;
            let v: u64 = match index {
                LIMIT_MAX_BOUND_UNIFORM_SETS => MAX_BIND_GROUPS as u64,
                LIMIT_MAX_FRAMEBUFFER_COLOR_ATTACHMENTS => l.max_color_attachments as u64,
                LIMIT_MAX_TEXTURES_PER_UNIFORM_SET => 128,
                LIMIT_MAX_SAMPLERS_PER_UNIFORM_SET => 128,
                LIMIT_MAX_STORAGE_BUFFERS_PER_UNIFORM_SET => 128,
                LIMIT_MAX_STORAGE_IMAGES_PER_UNIFORM_SET => 64,
                LIMIT_MAX_UNIFORM_BUFFERS_PER_UNIFORM_SET => 64,
                LIMIT_MAX_DRAW_INDEXED_INDEX => u32::MAX as u64,
                LIMIT_MAX_FRAMEBUFFER_HEIGHT => l.max_texture_dimension_2d as u64,
                LIMIT_MAX_FRAMEBUFFER_WIDTH => l.max_texture_dimension_2d as u64,
                LIMIT_MAX_TEXTURE_ARRAY_LAYERS => l.max_texture_array_layers as u64,
                LIMIT_MAX_TEXTURE_SIZE_1D => l.max_texture_dimension_1d as u64,
                LIMIT_MAX_TEXTURE_SIZE_2D => l.max_texture_dimension_2d as u64,
                LIMIT_MAX_TEXTURE_SIZE_3D => l.max_texture_dimension_3d as u64,
                LIMIT_MAX_TEXTURE_SIZE_CUBE => l.max_texture_dimension_2d as u64,
                LIMIT_MAX_TEXTURES_PER_SHADER_STAGE => 128,
                LIMIT_MAX_SAMPLERS_PER_SHADER_STAGE => 16,
                LIMIT_MAX_STORAGE_BUFFERS_PER_SHADER_STAGE => 8,
                LIMIT_MAX_STORAGE_IMAGES_PER_SHADER_STAGE => 64,
                LIMIT_MAX_UNIFORM_BUFFERS_PER_SHADER_STAGE => 64,
                LIMIT_MAX_PUSH_CONSTANT_SIZE => l.max_immediate_size as u64,
                LIMIT_MAX_UNIFORM_BUFFER_SIZE => l.max_uniform_buffer_binding_size,
                LIMIT_MAX_VERTEX_INPUT_ATTRIBUTE_OFFSET => l.max_vertex_buffer_array_stride as u64,
                LIMIT_MAX_VERTEX_INPUT_ATTRIBUTES => l.max_vertex_attributes as u64,
                LIMIT_MAX_VERTEX_INPUT_BINDINGS => l.max_vertex_buffers as u64,
                LIMIT_MAX_VERTEX_INPUT_BINDING_STRIDE => l.max_vertex_buffer_array_stride as u64,
                LIMIT_MIN_UNIFORM_BUFFER_OFFSET_ALIGNMENT => {
                    l.min_uniform_buffer_offset_alignment as u64
                }
                LIMIT_MAX_COMPUTE_SHARED_MEMORY_SIZE => l.max_compute_workgroup_storage_size as u64,
                LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_X => {
                    l.max_compute_workgroup_size_x as u64 * 65535
                }
                LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_Y => {
                    l.max_compute_workgroup_size_y as u64 * 65535
                }
                LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_Z => {
                    l.max_compute_workgroup_size_z as u64 * 65535
                }
                LIMIT_MAX_COMPUTE_WORKGROUP_INVOCATIONS => {
                    l.max_compute_workgroups_per_dimension as u64
                }
                LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_X => l.max_compute_workgroup_size_x as u64,
                LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_Y => l.max_compute_workgroup_size_y as u64,
                LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_Z => l.max_compute_workgroup_size_z as u64,
                LIMIT_MAX_VIEWPORT_DIMENSIONS_X => l.max_texture_dimension_2d as u64,
                LIMIT_MAX_VIEWPORT_DIMENSIONS_Y => l.max_texture_dimension_2d as u64,
                LIMIT_SUBGROUP_SIZE => 0,
                LIMIT_SUBGROUP_IN_SHADERS => 0,
                LIMIT_SUBGROUP_OPERATIONS => 0,
                LIMIT_VRS_TEXEL_WIDTH => 0,
                LIMIT_VRS_TEXEL_HEIGHT => 0,
                _ => 0,
            };
            v
        },
        0,
    )
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_memory_type(index: u32) -> u64 {
    with_device(
        |dev| match index {
            MEMORY_TEXTURES => dev.memory_textures,
            MEMORY_BUFFERS => dev.memory_buffers,
            _ => dev.memory_textures + dev.memory_buffers,
        },
        0,
    )
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_device_type() -> u32 {
    with_device(|dev| dev.device_type, DEVICE_TYPE_OTHER)
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_device_name(buf: *mut u8, cap: usize) -> u32 {
    let name = with_device(|dev| dev.device_name.clone(), String::new());
    if name.is_empty() || buf.is_null() || cap == 0 {
        return 0;
    }
    let bytes = name.as_bytes();
    let n = bytes.len().min(cap - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, n);
        *buf.add(n) = 0;
    }
    n as u32
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_pipeline_cache_uuid(buf: *mut u8) -> u32 {
    if buf.is_null() {
        return 1;
    }
    // Stable pseudo-UUID derived from the device name; wgpu exposes no
    // pipeline cache, so this only needs to be deterministic.
    let name = with_device(|dev| dev.device_name.clone(), String::from("wgpu"));
    let mut h: u64 = 0xcbf29ce484222325;
    for b in name.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let bytes = h.to_le_bytes();
    unsafe {
        for i in 0..16 {
            *buf.add(i) = bytes[i % 8] ^ (i as u8).wrapping_mul(0x5A);
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_swap_chain_ideal_formats(buf: *mut u32, max: u32) -> u32 {
    const FORMATS: [u32; 2] = [43, 36]; // DATA_FORMAT_B8G8R8A8_UNORM, DATA_FORMAT_R8G8B8A8_UNORM
    if buf.is_null() || max == 0 {
        return 2;
    }
    let n = FORMATS.len().min(max as usize);
    unsafe {
        for (i, f) in FORMATS.iter().take(n).enumerate() {
            *buf.add(i) = *f;
        }
    }
    n as u32
}

#[no_mangle]
pub extern "C" fn gdx_rd_set_resource_name(
    _kind: u32,
    _id: u64,
    _name: *const u8,
    _len: usize,
) -> u32 {
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_barrier() {}

#[no_mangle]
pub extern "C" fn gdx_rd_capture_timestamp(_query_id: u32) {}

#[no_mangle]
pub extern "C" fn gdx_rd_get_captured_timestamp(_query_id: u32) -> u64 {
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_captured_timestamps_begin() -> u64 {
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_captured_timestamps_end() -> u64 {
    0
}

#[no_mangle]
pub extern "C" fn gdx_rd_get_timestamp_period() -> f32 {
    1.0
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_create(
    id: u64,
    fmt: *const FfiTextureFormat,
    data: *const u8,
    data_len: usize,
) -> u32 {
    if fmt.is_null() {
        return 1;
    }
    let fmt = unsafe { *fmt };
    let data = unsafe { slice(data, data_len) };
    with_device_result(|dev| dev.texture_create(id, &fmt, data))
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_create_shared(
    id: u64,
    parent: u64,
    view: *const FfiTextureView,
) -> u32 {
    let view = if view.is_null() {
        FfiTextureView::default()
    } else {
        unsafe { *view }
    };
    with_device_result(|dev| dev.texture_create_shared(id, parent, &view))
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_update(
    id: u64,
    data: *const u8,
    data_len: usize,
    x: u32,
    y: u32,
    z: u32,
    w: u32,
    h: u32,
    d: u32,
    mip: u32,
    layer: u32,
) -> u32 {
    let data = unsafe { slice(data, data_len) };
    with_device_result(|dev| dev.texture_update(id, data, x, y, z, w, h, d, mip, layer))
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_data_size(id: u64, mip: u32) -> u64 {
    with_device(|dev| dev.texture_data_size(id, mip).unwrap_or(0), 0)
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_get_data(
    id: u64,
    mip: u32,
    layer: u32,
    buf: *mut u8,
    len: usize,
) -> u32 {
    if buf.is_null() || len == 0 {
        return 1;
    }
    let out = unsafe { std::slice::from_raw_parts_mut(buf, len) };
    with_device_result(|dev| dev.texture_get_data(id, mip, layer, out))
}

#[no_mangle]
pub extern "C" fn gdx_rd_buffer_create(
    id: u64,
    size: u64,
    usage: u32,
    data: *const u8,
    data_len: usize,
) -> u32 {
    let data = unsafe { slice(data, data_len) };
    with_device_result(|dev| dev.buffer_create(id, size, usage, data))
}

#[no_mangle]
pub extern "C" fn gdx_rd_buffer_update(
    id: u64,
    data: *const u8,
    data_len: usize,
    offset: u64,
) -> u32 {
    let data = unsafe { slice(data, data_len) };
    with_device_result(|dev| dev.buffer_update(id, data, offset))
}

#[no_mangle]
pub extern "C" fn gdx_rd_buffer_clear(id: u64, value: f32, offset: u64, size: u64) -> u32 {
    with_device_result(|dev| dev.buffer_clear(id, value, offset, size))
}

#[no_mangle]
pub extern "C" fn gdx_rd_buffer_get_data(id: u64, buf: *mut u8, len: usize) -> u32 {
    if buf.is_null() || len == 0 {
        return 1;
    }
    let out = unsafe { std::slice::from_raw_parts_mut(buf, len) };
    with_device_result(|dev| dev.buffer_get_data(id, out))
}

#[no_mangle]
pub extern "C" fn gdx_rd_sampler_create(id: u64, st: *const FfiSamplerState) -> u32 {
    if st.is_null() {
        return 1;
    }
    let st = unsafe { *st };
    with_device_result(|dev| dev.sampler_create(id, &st))
}

#[no_mangle]
pub extern "C" fn gdx_rd_uniform_set_create(
    id: u64,
    entries: *const FfiUniformEntry,
    count: u32,
) -> u32 {
    let entries = unsafe { raw_objects(entries, count as usize) };
    with_device_result(|dev| dev.uniform_set_create(id, entries))
}

#[no_mangle]
pub extern "C" fn gdx_rd_fb_format_create(
    id: u64,
    attachments: *const FfiAttachmentFormat,
    count: u32,
    depth_format: u32,
) -> u32 {
    let attachments = unsafe { raw_objects(attachments, count as usize) };
    with_device_result(|dev| dev.fb_format_create(id, attachments, depth_format))
}

#[no_mangle]
pub extern "C" fn gdx_rd_fb_create(
    id: u64,
    format_id: u64,
    texture_ids: *const u64,
    count: u32,
) -> u32 {
    let texture_ids = unsafe { raw_objects(texture_ids, count as usize) };
    with_device_result(|dev| dev.framebuffer_create(id, format_id, texture_ids))
}

#[no_mangle]
pub extern "C" fn gdx_rd_vertex_format_create(
    id: u64,
    attrs: *const FfiVertexAttribute,
    count: u32,
) -> u32 {
    let attrs = unsafe { raw_objects(attrs, count as usize) };
    with_device_result(|dev| dev.vertex_format_create(id, attrs))
}

#[no_mangle]
pub extern "C" fn gdx_rd_vertex_array_create(
    id: u64,
    format_id: u64,
    buffers: *const u64,
    offsets: *const u64,
    count: u32,
) -> u32 {
    let buffers = unsafe { raw_objects(buffers, count as usize) };
    let offsets = unsafe { raw_objects(offsets, count as usize) };
    with_device_result(|dev| dev.vertex_array_create(id, format_id, buffers, offsets))
}

#[no_mangle]
pub extern "C" fn gdx_rd_index_array_create(
    id: u64,
    buffer_id: u64,
    offset: u64,
    count: u32,
    uint32: u32,
) -> u32 {
    with_device_result(|dev| {
        dev.index_array_create(id, buffer_id, offset, count)?;
        dev.index_array_set_format(id, uint32 != 0)
    })
}

#[no_mangle]
pub extern "C" fn gdx_rd_shader_create(id: u64, stages: *const FfiStageSpirv, count: u32) -> u32 {
    let raw = unsafe { raw_objects(stages, count as usize) };
    let stages: Vec<(u32, &[u8])> = raw
        .iter()
        .map(|s| {
            (s.stage, unsafe {
                if s.data.is_null() || s.size == 0 {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(s.data, s.size)
                }
            })
        })
        .collect();
    with_device_result(|dev| dev.shader_create(id, &stages))
}

#[no_mangle]
pub extern "C" fn gdx_rd_render_pipeline_create(
    id: u64,
    desc: *const FfiRenderPipelineDesc,
    attachments: *const FfiColorBlendAttachment,
    spec_constants: *const FfiSpecConstant,
    spec_count: u32,
) -> u32 {
    if desc.is_null() {
        return 1;
    }
    let desc = unsafe { *desc };
    let attachments = unsafe { raw_objects(attachments, desc.attachment_count as usize) };
    let spec = unsafe { raw_objects(spec_constants, spec_count as usize) };
    with_device_result(|dev| dev.render_pipeline_create(id, &desc, attachments, spec))
}

#[no_mangle]
pub extern "C" fn gdx_rd_compute_pipeline_create(
    id: u64,
    shader_id: u64,
    spec_constants: *const FfiSpecConstant,
    spec_count: u32,
) -> u32 {
    let spec = unsafe { raw_objects(spec_constants, spec_count as usize) };
    with_device_result(|dev| dev.compute_pipeline_create(id, shader_id, spec))
}

#[no_mangle]
pub extern "C" fn gdx_rd_draw_list_execute(
    params: *const FfiDrawListParams,
    stream: *const u8,
    len: usize,
) -> u32 {
    if params.is_null() {
        return 1;
    }
    let params = unsafe { *params };
    let stream = unsafe { slice(stream, len) };
    with_device_result(|dev| dev.draw_list_execute(&params, stream))
}

#[no_mangle]
pub extern "C" fn gdx_rd_compute_list_execute(stream: *const u8, len: usize) -> u32 {
    let stream = unsafe { slice(stream, len) };
    with_device_result(|dev| dev.compute_list_execute(stream))
}

#[no_mangle]
pub extern "C" fn gdx_rd_begin_frame() -> u32 {
    with_device_result(|dev| dev.begin_frame())
}

#[no_mangle]
pub extern "C" fn gdx_rd_end_frame() -> u32 {
    with_device_result(|dev| dev.submit_frame())
}

#[no_mangle]
pub extern "C" fn gdx_rd_swap_buffers() -> u32 {
    with_device_result(|dev| dev.swap_buffers())
}

#[no_mangle]
pub extern "C" fn gdx_rd_sync() -> u32 {
    with_device_result(|dev| dev.sync())
}

#[no_mangle]
pub extern "C" fn gdx_rd_resize_screen(width: u32, height: u32) -> u32 {
    with_device_result(|dev| dev.resize_screen(width, height))
}

#[no_mangle]
pub extern "C" fn gdx_rd_screen_size(out_w: *mut u32, out_h: *mut u32) {
    let (w, h) = with_device(|dev| dev.screen_size(), (0, 0));
    unsafe {
        if !out_w.is_null() {
            *out_w = w;
        }
        if !out_h.is_null() {
            *out_h = h;
        }
    }
}

#[no_mangle]
pub extern "C" fn gdx_rd_screen_format_id() -> u32 {
    with_device(|dev| dev.screen_format_id(), 37)
}

#[no_mangle]
pub extern "C" fn gdx_rd_free(kind: u32, id: u64) -> u32 {
    with_device(
        |dev| {
            if dev.free(kind, id) {
                0
            } else {
                device_map_err(format!("free: unknown resource kind {} id {}", kind, id))
            }
        },
        1,
    )
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_info(
    id: u64,
    out_w: *mut u32,
    out_h: *mut u32,
    out_depth: *mut u32,
    out_layers: *mut u32,
    out_mipmaps: *mut u32,
    out_format: *mut u32,
) -> u32 {
    with_device(
        |dev| match dev.texture_info(id) {
            Some((w, h, d, l, m, f)) => {
                unsafe {
                    if !out_w.is_null() {
                        *out_w = w;
                    }
                    if !out_h.is_null() {
                        *out_h = h;
                    }
                    if !out_depth.is_null() {
                        *out_depth = d;
                    }
                    if !out_layers.is_null() {
                        *out_layers = l;
                    }
                    if !out_mipmaps.is_null() {
                        *out_mipmaps = m;
                    }
                    if !out_format.is_null() {
                        *out_format = f;
                    }
                }
                0
            }
            None => 1,
        },
        1,
    )
}

#[no_mangle]
pub extern "C" fn gdx_rd_buffer_info(id: u64, out_size: *mut u64) -> u32 {
    with_device(
        |dev| match dev.buffer_size(id) {
            Some(s) => {
                unsafe {
                    if !out_size.is_null() {
                        *out_size = s;
                    }
                }
                0
            }
            None => 1,
        },
        1,
    )
}

#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub extern "C" fn gdx_rd_texture_copy(
    from: u64,
    to: u64,
    from_x: u32,
    from_y: u32,
    from_z: u32,
    to_x: u32,
    to_y: u32,
    to_z: u32,
    width: u32,
    height: u32,
    depth: u32,
    src_mip: u32,
    dst_mip: u32,
    src_layer: u32,
    dst_layer: u32,
) -> u32 {
    with_device_result(|dev| {
        dev.texture_copy(
            from, to, from_x, from_y, from_z, to_x, to_y, to_z, width, height, depth, src_mip,
            dst_mip, src_layer, dst_layer,
        )
    })
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_clear(
    id: u64,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
    base_mip: u32,
    mipmaps: u32,
    base_layer: u32,
    layers: u32,
) -> u32 {
    with_device_result(|dev| {
        dev.texture_clear(id, [r, g, b, a], base_mip, mipmaps, base_layer, layers)
    })
}

#[no_mangle]
pub extern "C" fn gdx_rd_texture_resolve_multisample(from: u64, to: u64) -> u32 {
    with_device_result(|dev| dev.texture_resolve_multisample(from, to))
}

#[no_mangle]
pub extern "C" fn gdx_rd_shader_vertex_input_mask(id: u64) -> u64 {
    with_device(|dev| dev.shader_vertex_input_mask(id), 0)
}

#[no_mangle]
pub extern "C" fn gdx_rd_shader_workgroup_size(
    id: u64,
    out_x: *mut u32,
    out_y: *mut u32,
    out_z: *mut u32,
) {
    let (x, y, z) = with_device(
        |dev| {
            let s = dev.shader_workgroup_size(id);
            (s[0], s[1], s[2])
        },
        (0, 0, 0),
    );
    unsafe {
        if !out_x.is_null() {
            *out_x = x;
        }
        if !out_y.is_null() {
            *out_y = y;
        }
        if !out_z.is_null() {
            *out_z = z;
        }
    }
}
