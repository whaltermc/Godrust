//! The only crate that exports the C ABI. See docs/FFI.md.
//! PCK POD types are defined here (not re-exported) so cbindgen emits them
//! into gdx_ffi.h. They mirror gdx_pck's repr(C) types field-for-field.

pub const GDX_ABI_VERSION: u32 = 1;

/// Error codes returned by the PCK parser (negative = error).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PckError {
    Ok = 0,
    TooShort = -1,
    BadMagic = -2,
    BadVersion = -3,
    Truncated = -4,
    NotFound = -5,
}

/// One PCK file entry. All fields are fixed-width PODs.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct PckEntry {
    pub offset: u64,
    pub size: u64,
    pub md5: [u8; 16],
    pub flags: u32,
    pub encrypted: bool,
}

/// Render pass description (POD), for render graph construction.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RenderPassDesc {
    pub name_hash: u32,
    pub clear_color_r: f32,
    pub clear_color_g: f32,
    pub clear_color_b: f32,
    pub clear_color_a: f32,
    pub load_op: u32,
    pub store_op: u32,
}

/// A single draw command (POD, sorted by material/shader/state).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DrawCmd {
    pub pipeline_handle: u64,
    pub bind_group_handle: u64,
    pub vertex_buffer: u64,
    pub index_buffer: u64,
    pub index_count: u32,
    pub instance_count: u32,
    pub first_index: u32,
    pub vertex_offset: i32,
    pub first_instance: u32,
    pub sort_key: u64,
}

/// Bounding sphere (POD) for culling.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BoundingSphere {
    pub center_x: f32,
    pub center_y: f32,
    pub center_z: f32,
    pub radius: f32,
}

/// Frustum planes (6 planes: left, right, bottom, top, near, far) for culling.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct FrustumPlanes {
    pub planes: [[f32; 4]; 6],
}

/// Navmesh polygon vertex (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct NavVertex {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Navmesh polygon (references vertex indices).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct NavPolygon {
    pub vertex_indices: [u32; 4],
    pub vertex_count: u32,
}

/// A pathfinding result waypoint (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct NavPathPoint {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

/// Audio channel state (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct AudioChannelState {
    pub volume: f32,  // 0.0 to 1.0+
    pub pan: f32,     // -1.0 (left) to 1.0 (right)
    pub pitch: f32,   // 1.0 = normal speed
    pub looping: u32, // 0 = no, 1 = yes
    pub playing: u32, // 0 = stopped, 1 = playing
}

#[no_mangle]
pub extern "C" fn gdx_abi_version() -> u32 {
    GDX_ABI_VERSION
}

/// Initialise the Rust side. Returns 0 on success.
#[no_mangle]
pub extern "C" fn gdx_init() -> i32 {
    std::panic::set_hook(Box::new(|info| {
        eprintln!("gdx panic: {info}");
        std::process::abort();
    }));
    0
}

/// Parse a PCK image. Delegates to gdx_pck::gdx_pck_parse.
///
/// # Safety
/// `data` must be valid for reads of `len` bytes. This function does not free `data`.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_parse(data: *const u8, len: usize, rid: u64) -> i32 {
    unsafe { gdx_pck::gdx_pck_parse(data, len, rid) }
}

/// Look up a path in a PCK index. Delegates to gdx_pck::gdx_pck_lookup.
///
/// # Safety
/// `path` must be valid for reads of `len` bytes. `out` must be a valid,
/// aligned, writable pointer to a `PckEntry`.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_lookup(
    rid: u64,
    path: *const u8,
    len: usize,
    out: *mut PckEntry,
) -> i32 {
    // gdx_pck and gdx_ffi PckEntry are repr(C) with identical layout, so the
    // pointer can be re-interpreted across the crate boundary.
    unsafe { gdx_pck::gdx_pck_lookup(rid, path, len, out as *mut gdx_pck::PckEntry) }
}

/// Open an fd-backed PCK source. Takes ownership of `raw_fd`.
///
/// # Safety
/// `raw_fd` must be a valid, open file descriptor.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_open_fd(
    raw_fd: i32,
    pck_offset: u64,
    file_len: u64,
    rid: u64,
) -> i32 {
    unsafe { gdx_pck::gdx_pck_open_fd(raw_fd, pck_offset, file_len, rid) }
}

/// Read bytes at `file_offset` into `dst` via pread. Returns bytes read, or
/// negative on error / not-found.
///
/// # Safety
/// `path` and `dst` must be valid for `path_len`/`dst_len` bytes; `dst`
/// writable.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_read_at(
    rid: u64,
    path: *const u8,
    path_len: usize,
    dst: *mut u8,
    dst_len: usize,
    file_offset: u64,
) -> i64 {
    unsafe { gdx_pck::gdx_pck_read_at(rid, path, path_len, dst, dst_len, file_offset) }
}

/// Return the size of the entry at `path`, or -2 if not found.
///
/// # Safety
/// `path` must be valid for `path_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_entry_size(rid: u64, path: *const u8, path_len: usize) -> i64 {
    unsafe { gdx_pck::gdx_pck_entry_size(rid, path, path_len) }
}

/// Drop the fd-backed source for `rid`.
///
/// # Safety
/// Callers must not use `rid` after this returns.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_close(rid: u64) {
    unsafe { gdx_pck::gdx_pck_close(rid) }
}

/// Set the AES-256 encryption key for a PCK index.
///
/// # Safety
/// `key` must be valid for `key_len` bytes (must be 32 for AES-256).
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_set_key(rid: u64, key: *const u8, key_len: usize) -> i32 {
    unsafe { gdx_pck::gdx_pck_set_key(rid, key, key_len) }
}

/// Decrypt AES-256-CFB in place. CFB mode uses the same operation for
/// encryption and decryption (XOR with keystream).
///
/// # Safety
/// `key` must be 32 bytes, `iv` must be 16 bytes, `data` must be valid for
/// `data_len` bytes and writable.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_aes256_cfb_decrypt(
    key: *const u8,
    iv: *const u8,
    data: *mut u8,
    data_len: usize,
) -> i32 {
    unsafe { gdx_pck::gdx_pck_aes256_cfb_decrypt(key, iv, data, data_len) }
}

/// Decompress raw DEFLATE data (no zlib wrapper).
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out` and `out_len` must be
/// valid, writable pointers. `*out` must be freed with `gdx_io_buffer_free`.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_deflate_decompress(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    unsafe { gdx_io::gdx_io_deflate_decompress(input, input_len, out, out_len) }
}

/// Decompress gzip data (DEFLATE with gzip header/wrapper).
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out` and `out_len` must be
/// valid, writable pointers. `*out` must be freed with `gdx_io_buffer_free`.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_gzip_decompress(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    unsafe { gdx_io::gdx_io_gzip_decompress(input, input_len, out, out_len) }
}

/// Free a buffer previously allocated by a `gdx_io_*_decompress` call.
///
/// # Safety
/// `ptr` must have been returned by a `gdx_io_*_decompress` call with the same
/// `len`; `ptr` must not be used after this call.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_buffer_free(ptr: *mut u8, len: usize) {
    unsafe { gdx_io::gdx_io_buffer_free(ptr, len) }
}

/// Decode a PNG image to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
/// must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_png_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    unsafe { gdx_io::gdx_io_png_decode(input, input_len, out, out_len, out_width, out_height) }
}

/// Decode a JPEG image to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
/// must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_jpeg_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    unsafe { gdx_io::gdx_io_jpeg_decode(input, input_len, out, out_len, out_width, out_height) }
}

/// Decode a WAV audio file to raw PCM samples.
/// `out` receives a heap-allocated PCM buffer (must be freed with `gdx_io_buffer_free`).
/// `out_sample_rate`, `out_channels`, `out_bits_per_sample` receive format info.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. Output pointers must be valid,
/// writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_wav_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_sample_rate: *mut u32,
    out_channels: *mut u32,
    out_bits_per_sample: *mut u32,
) -> i32 {
    unsafe {
        gdx_io::gdx_io_wav_decode(
            input,
            input_len,
            out,
            out_len,
            out_sample_rate,
            out_channels,
            out_bits_per_sample,
        )
    }
}

/// Decode a BC1/BC2/BC3 compressed texture to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. Output pointers must be valid,
/// writable pointers. `format` must be 1 (BC1), 2 (BC2), or 3 (BC3).
#[no_mangle]
pub unsafe extern "C" fn gdx_io_bc_decode(
    input: *const u8,
    input_len: usize,
    width: u32,
    height: u32,
    format: u32,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    unsafe {
        gdx_io::gdx_io_bc_decode(
            input, input_len, width, height, format, out, out_len, out_w, out_h,
        )
    }
}

/// Load a TTF/OTF font from memory. Returns a FontHandle or 0 on failure.
///
/// # Safety
/// `data` must be valid for `data_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_font_load(data: *const u8, data_len: usize) -> u64 {
    unsafe { gdx_io::gdx_io_font_load(data, data_len) }
}

/// Rasterize a glyph at `px_size` pixels. Returns an alpha mask in `out`/`out_len`.
///
/// # Safety
/// `out`, `out_width`, `out_height` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_font_rasterize(
    handle: u64,
    codepoint: u32,
    px_size: f32,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    unsafe {
        gdx_io::gdx_io_font_rasterize(
            handle, codepoint, px_size, out, out_len, out_width, out_height,
        )
    }
}

/// Free a loaded font.
///
/// # Safety
/// `handle` must have been returned by `gdx_io_font_load`.
#[no_mangle]
pub unsafe extern "C" fn gdx_io_font_free(handle: u64) {
    unsafe { gdx_io::gdx_io_font_free(handle) }
}

/// Create a GPU context handle (stub: wgpu instance creation deferred).
///
/// # Safety
/// Caller must eventually call `gdx_gpu_destroy_context` with the returned handle.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_create_context() -> u64 {
    unsafe { gdx_gpu::gdx_gpu_create_context() }
}

/// Destroy a GPU context and free all associated resources.
///
/// # Safety
/// `handle` must have been returned by `gdx_gpu_create_context`.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_destroy_context(handle: u64) {
    unsafe { gdx_gpu::gdx_gpu_destroy_context(handle) }
}

/// Create a surface slot (stub).
///
/// # Safety
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_create_surface(gpu_handle: u64, window_ptr: u64) -> u64 {
    unsafe { gdx_gpu::gdx_gpu_create_surface(gpu_handle, window_ptr) }
}

/// Destroy a surface slot.
///
/// # Safety
/// `surface_handle` must have been returned by `gdx_gpu_create_surface`.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_destroy_surface(surface_handle: u64) {
    unsafe { gdx_gpu::gdx_gpu_destroy_surface(surface_handle) }
}

/// Configure a surface (stub: stores dimensions only).
///
/// # Safety
/// `surface_handle` and `gpu_handle` must be valid handles.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_configure_surface(
    surface_handle: u64,
    gpu_handle: u64,
    width: u32,
    height: u32,
    format: u32,
) -> i32 {
    unsafe { gdx_gpu::gdx_gpu_configure_surface(surface_handle, gpu_handle, width, height, format) }
}

/// Begin a frame (stub: returns surface handle).
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_begin_frame(surface_handle: u64) -> u64 {
    unsafe { gdx_gpu::gdx_gpu_begin_frame(surface_handle) }
}

/// End a frame (stub: no-op).
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_end_frame(surface_handle: u64) -> i32 {
    unsafe { gdx_gpu::gdx_gpu_end_frame(surface_handle) }
}

/// Get the wgpu Queue handle for a GPU context.
///
/// # Safety
/// `gpu_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_get_queue(gpu_handle: u64) -> u64 {
    unsafe { gdx_gpu::gdx_gpu_get_queue(gpu_handle) }
}

// ---------------------------------------------------------------------------
// Command buffer POD types (re-exported from gdx_gpu for cbindgen header).
// ---------------------------------------------------------------------------

/// Command opcodes for the render command buffer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum GfxCmdOp {
    Noop = 0,
    SetViewport = 1,
    SetScissor = 2,
    DrawTextureRect = 3,
    DrawMesh = 4,
    BeginRenderPass = 5,
    EndRenderPass = 6,
}

/// POD command header: opcode + size of following payload bytes.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GfxCmdHeader {
    pub opcode: u32,
    pub payload_size: u32,
}

/// SetViewport payload: x, y, width, height (f32).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct GfxCmdSetViewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// SetScissor payload: x, y, width, height (u32).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GfxCmdSetScissor {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// DrawTextureRect payload.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct GfxCmdDrawTextureRect {
    pub texture_rid: u64,
    pub dst_x: f32,
    pub dst_y: f32,
    pub dst_w: f32,
    pub dst_h: f32,
    pub src_x: f32,
    pub src_y: f32,
    pub src_w: f32,
    pub src_h: f32,
}

/// DrawMesh payload.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GfxCmdDrawMesh {
    pub mesh_rid: u64,
    pub material_rid: u64,
    pub instance_count: u32,
}

// ---------------------------------------------------------------------------
// Command buffer FFI wrappers.
// ---------------------------------------------------------------------------

/// Append a POD command to the surface's command buffer.
///
/// # Safety
/// `surface_handle` must be valid. `cmd` must point to a valid `GfxCmdHeader`
/// followed by `header.payload_size` bytes of command payload.
#[no_mangle]
pub unsafe extern "C" fn gfx_cmd_append(
    surface_handle: u64,
    cmd: *const u8,
    cmd_len: usize,
) -> i32 {
    unsafe { gdx_gpu::gfx_cmd_append(surface_handle, cmd, cmd_len) }
}

/// Reset (clear) the command buffer for a surface.
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_cmd_reset(surface_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_cmd_reset(surface_handle) }
}

/// Execute the command buffer for a surface against the current frame.
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_cmd_execute(surface_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_cmd_execute(surface_handle) }
}

/// Get the current size (in bytes) of the command buffer for a surface.
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_cmd_size(surface_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_cmd_size(surface_handle) }
}

/// Get a pointer to the command buffer data for a surface (read-only).
/// `out_len` receives the byte count.
///
/// # Safety
/// `surface_handle` and `out_len` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_cmd_data(surface_handle: u64, out_len: *mut i32) -> *const u8 {
    unsafe { gdx_gpu::gfx_cmd_data(surface_handle, out_len) }
}

/// Create a wgpu ShaderModule from WGSL source.
///
/// # Safety
/// `wgsl` must be valid UTF-8 for `wgsl_len` bytes.
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_create(
    gpu_handle: u64,
    wgsl: *const u8,
    wgsl_len: usize,
) -> u64 {
    unsafe { gdx_gpu::gfx_shader_create(gpu_handle, wgsl, wgsl_len) }
}

/// Destroy a shader module.
///
/// # Safety
/// `handle` must have been returned by `gfx_shader_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_shader_destroy(handle) }
}

/// Create a render pipeline from a shader module.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_create(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_pipeline_create(gpu_handle, shader_handle, surface_format) }
}

/// Destroy a render pipeline.
///
/// # Safety
/// `handle` must have been returned by `gfx_pipeline_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_pipeline_destroy(handle) }
}

/// Create a wgpu Texture.
///
/// # Safety
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
#[no_mangle]
pub unsafe extern "C" fn gfx_texture_create(
    gpu_handle: u64,
    width: u32,
    height: u32,
    format: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_texture_create(gpu_handle, width, height, format) }
}

/// Upload pixel data to a texture.
///
/// # Safety
/// `texture_handle` must be valid. `data` must be valid for `data_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_texture_upload(
    texture_handle: u64,
    data: *const u8,
    data_len: usize,
) -> i32 {
    unsafe { gdx_gpu::gfx_texture_upload(texture_handle, data, data_len) }
}

/// Destroy a texture.
///
/// # Safety
/// `handle` must have been returned by `gfx_texture_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_texture_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_texture_destroy(handle) }
}

/// Create a bind group layout.
///
/// # Safety
/// `gpu_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_layout_create(gpu_handle: u64) -> u64 {
    unsafe { gdx_gpu::gfx_bind_group_layout_create(gpu_handle) }
}

/// Destroy a bind group layout.
///
/// # Safety
/// `handle` must have been returned by `gfx_bind_group_layout_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_layout_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_bind_group_layout_destroy(handle) }
}

/// Create a bind group.
///
/// # Safety
/// `gpu_handle`, `layout_handle`, and `texture_handle` must be valid.
/// `uniform_buffer_handle` may be 0 (no uniform buffer).
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_create(
    gpu_handle: u64,
    layout_handle: u64,
    texture_handle: u64,
    _sampler_handle: u64,
    uniform_buffer_handle: u64,
) -> u64 {
    unsafe {
        gdx_gpu::gfx_bind_group_create(
            gpu_handle,
            layout_handle,
            texture_handle,
            _sampler_handle,
            uniform_buffer_handle,
        )
    }
}

/// Destroy a bind group.
///
/// # Safety
/// `handle` must have been returned by `gfx_bind_group_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_bind_group_destroy(handle) }
}

/// Convert Godot GLSL shader source to WGSL via naga.
///
/// `source` is Godot shader source (Vulkan-flavoured GLSL from ShaderCompiler).
/// `stage` is the shader stage (0=vertex, 1=fragment, 2=compute).
/// `engine_version` is used to key the disk cache (e.g. "4.1.4").
/// `out_wgsl` receives a heap-allocated buffer (freed with gfx_shader_buffer_free).
/// `out_wgsl_len` receives the byte count.
///
/// # Safety
/// `source` must be valid UTF-8 for `source_len` bytes.
/// `engine_version` must be valid UTF-8 for `engine_version_len` bytes.
/// `out_wgsl` and `out_wgsl_len` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_convert(
    source: *const u8,
    source_len: usize,
    stage: u32,
    engine_version: *const u8,
    engine_version_len: usize,
    out_wgsl: *mut *mut u8,
    out_wgsl_len: *mut usize,
) -> i32 {
    unsafe {
        gdx_shader::gdx_shader_convert(
            source,
            source_len,
            stage,
            engine_version,
            engine_version_len,
            out_wgsl,
            out_wgsl_len,
        )
    }
}

/// Free a buffer previously allocated by gfx_shader_convert.
///
/// # Safety
/// `ptr` must have been returned by `gfx_shader_convert` with the same `len`.
/// `ptr` must not be used after this call.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_buffer_free(ptr: *mut u8, len: usize) {
    unsafe { gdx_shader::gdx_shader_buffer_free(ptr, len) }
}

/// Create a render pipeline from a compiled shader module.
///
/// `gpu_handle` is the GPU context handle from gdx_gpu_create_context.
/// `shader_handle` is from gfx_shader_create.
/// `surface_format` is the wgpu::TextureFormat as u32.
///
/// Returns a pipeline handle or 0 on failure.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_create_pipeline(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
) -> u64 {
    unsafe { gdx_shader::gdx_shader_create_pipeline(gpu_handle, shader_handle, surface_format) }
}

/// Destroy a pipeline.
///
/// # Safety
/// `handle` must have been returned by `gfx_shader_create_pipeline`.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_destroy_pipeline(handle: u64) {
    unsafe { gdx_shader::gdx_shader_destroy_pipeline(handle) }
}

// ---------------------------------------------------------------------------
// Render graph FFI wrappers.
// ---------------------------------------------------------------------------

/// Create a render graph.
///
/// # Safety
/// Caller must eventually call `gfx_render_graph_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_render_graph_create() -> u64 {
    unsafe { gdx_gpu::gfx_render_graph_create() }
}

/// Destroy a render graph.
///
/// # Safety
/// `handle` must have been returned by `gfx_render_graph_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_render_graph_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_render_graph_destroy(handle) }
}

/// Add a render pass to a render graph.
///
/// # Safety
/// `handle` must be valid. `desc` must point to a valid `RenderPassDesc`.
#[no_mangle]
pub unsafe extern "C" fn gfx_render_graph_add_pass(
    handle: u64,
    desc: *const RenderPassDesc,
) -> i32 {
    unsafe { gdx_gpu::gfx_render_graph_add_pass(handle, desc as *const gdx_gpu::RenderPassDesc) }
}

/// Get the number of render passes in a graph.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_render_graph_pass_count(handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_render_graph_pass_count(handle) }
}

// ---------------------------------------------------------------------------
// Draw list FFI wrappers.
// ---------------------------------------------------------------------------

/// Create an empty draw list.
///
/// # Safety
/// Caller must eventually call `gfx_draw_list_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_create() -> u64 {
    unsafe { gdx_gpu::gfx_draw_list_create() }
}

/// Destroy a draw list.
///
/// # Safety
/// `handle` must have been returned by `gfx_draw_list_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_draw_list_destroy(handle) }
}

/// Append a draw command to a draw list.
///
/// # Safety
/// `handle` and `cmd` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_append(handle: u64, cmd: *const DrawCmd) -> i32 {
    unsafe { gdx_gpu::gfx_draw_list_append(handle, cmd as *const gdx_gpu::DrawCmd) }
}

/// Get the number of draw commands in a list.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_cmd_count(handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_draw_list_cmd_count(handle) }
}

/// Sort draw commands by sort_key (ascending).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_sort(handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_draw_list_sort(handle) }
}

/// Execute a draw list against a surface: create pipelines, bind textures,
/// upload vertex data, record draw calls, and submit to the queue.
///
/// # Safety
/// `draw_list_handle` and `surface_handle` must be valid.
/// `camera_uniform_buffer` may be 0 (no camera uniforms).
#[no_mangle]
pub unsafe extern "C" fn gfx_draw_list_execute(
    draw_list_handle: u64,
    surface_handle: u64,
    camera_uniform_buffer: u64,
) -> i32 {
    unsafe { gdx_gpu::gfx_draw_list_execute(draw_list_handle, surface_handle, camera_uniform_buffer) }
}

/// Create a render pipeline from separate vertex and fragment shader modules.
///
/// # Safety
/// `gpu_handle`, `vertex_shader_handle`, and `fragment_shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_create_from_stages(
    gpu_handle: u64,
    vertex_shader_handle: u64,
    fragment_shader_handle: u64,
    surface_format: u32,
) -> u64 {
    unsafe {
        gdx_gpu::gfx_pipeline_create_from_stages(
            gpu_handle,
            vertex_shader_handle,
            fragment_shader_handle,
            surface_format,
        )
    }
}

/// Create a GPU buffer.
///
/// # Safety
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
#[no_mangle]
pub unsafe extern "C" fn gfx_buffer_create(
    gpu_handle: u64,
    size: u64,
    usage: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_buffer_create(gpu_handle, size, usage) }
}

/// Upload data to a GPU buffer.
///
/// # Safety
/// `buffer_handle` must be valid. `data` must be valid for `data_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_buffer_set_data(
    buffer_handle: u64,
    data: *const u8,
    data_len: usize,
    offset: u64,
) -> i32 {
    unsafe { gdx_gpu::gfx_buffer_set_data(buffer_handle, data, data_len, offset) }
}

/// Destroy a GPU buffer.
///
/// # Safety
/// `handle` must have been returned by `gfx_buffer_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_buffer_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_buffer_destroy(handle) }
}

/// Create a sampler.
///
/// # Safety
/// `gpu_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_sampler_create(
    gpu_handle: u64,
    mag_filter: u32,
    min_filter: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_sampler_create(gpu_handle, mag_filter, min_filter) }
}

/// Destroy a sampler.
///
/// # Safety
/// `handle` must have been returned by `gfx_sampler_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_sampler_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_sampler_destroy(handle) }
}

/// Create a texture view.
///
/// # Safety
/// `texture_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_texture_view_create(texture_handle: u64) -> u64 {
    unsafe { gdx_gpu::gfx_texture_view_create(texture_handle) }
}

/// Destroy a texture view.
///
/// # Safety
/// `handle` must have been returned by `gfx_texture_view_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_texture_view_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_texture_view_destroy(handle) }
}

/// Create a pipeline layout from bind group layouts.
///
/// # Safety
/// `gpu_handle` must be valid. `layout_handles` must point to `count` valid bind group layout handles.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_layout_create(
    gpu_handle: u64,
    layout_handles: *const u64,
    count: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_pipeline_layout_create(gpu_handle, layout_handles, count) }
}

/// Destroy a pipeline layout.
///
/// # Safety
/// `handle` must have been returned by `gfx_pipeline_layout_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_layout_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_pipeline_layout_destroy(handle) }
}

/// Set backend priority order for GPU context creation.
///
/// # Safety
/// `priorities` must point to 3 valid `GpuBackend` values.
#[no_mangle]
pub unsafe extern "C" fn gfx_gpu_set_backend_priority(priorities: *const u32) -> i32 {
    unsafe { gdx_gpu::gfx_gpu_set_backend_priority(priorities as *const gdx_gpu::GpuBackend) }
}

/// Get current backend priority order.
///
/// # Safety
/// `out` must point to valid memory for 3 `GpuBackend` values.
#[no_mangle]
pub unsafe extern "C" fn gfx_gpu_get_backend_priority(out: *mut u32) -> i32 {
    unsafe { gdx_gpu::gfx_gpu_get_backend_priority(out as *mut gdx_gpu::GpuBackend) }
}

/// Create a camera.
///
/// # Safety
/// `gpu_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_create(gpu_handle: u64) -> u64 {
    unsafe { gdx_gpu::gfx_camera_create(gpu_handle) }
}

/// Destroy a camera.
///
/// # Safety
/// `handle` must have been returned by `gfx_camera_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_camera_destroy(handle) }
}

/// Set camera transform (view matrix).
///
/// # Safety
/// `handle` must be valid. `transform` must point to 16 f32 (column-major 4x4 matrix).
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_set_transform(
    handle: u64,
    transform: *const f32,
) -> i32 {
    unsafe { gdx_gpu::gfx_camera_set_transform(handle, transform) }
}

/// Set camera projection matrix.
///
/// # Safety
/// `handle` must be valid. `projection` must point to 16 f32 (column-major 4x4 matrix).
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_set_projection(
    handle: u64,
    projection: *const f32,
) -> i32 {
    unsafe { gdx_gpu::gfx_camera_set_projection(handle, projection) }
}

/// Get camera uniform data pointer and size.
///
/// # Safety
/// `handle` must be valid. `out_data` and `out_size` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_get_uniform(
    handle: u64,
    out_data: *mut *const f32,
    out_size: *mut usize,
) -> i32 {
    unsafe { gdx_gpu::gfx_camera_get_uniform(handle, out_data, out_size) }
}

// ---------------------------------------------------------------------------
// Culling FFI wrappers.
// ---------------------------------------------------------------------------

/// Create an empty culler.
///
/// # Safety
/// Caller must eventually call `gfx_culler_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_culler_create() -> u64 {
    unsafe { gdx_gpu::gfx_culler_create() }
}

/// Destroy a culler.
///
/// # Safety
/// `handle` must have been returned by `gfx_culler_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_culler_destroy(handle: u64) {
    unsafe { gdx_gpu::gfx_culler_destroy(handle) }
}

/// Add a bounding sphere to a culler. Returns the sphere index.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_culler_add_sphere(handle: u64, sphere: *const BoundingSphere) -> i32 {
    unsafe { gdx_gpu::gfx_culler_add_sphere(handle, sphere as *const gdx_gpu::BoundingSphere) }
}

/// Cull spheres against frustum planes. Returns count of visible spheres.
/// Writes visible indices to `out_indices` (must hold `sphere_count` ints).
///
/// # Safety
/// `handle`, `planes`, `out_indices` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_culler_cull(
    handle: u64,
    planes: *const FrustumPlanes,
    out_indices: *mut i32,
) -> i32 {
    unsafe {
        gdx_gpu::gfx_culler_cull(handle, planes as *const gdx_gpu::FrustumPlanes, out_indices)
    }
}

/// Get sphere count in a culler.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_culler_sphere_count(handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_culler_sphere_count(handle) }
}

// ---------------------------------------------------------------------------
// Navigation FFI wrappers.
// ---------------------------------------------------------------------------

/// Create a new navmesh.
///
/// # Safety
/// Caller must eventually call `gfx_navmesh_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_create() -> u64 {
    unsafe { gdx_physics::gfx_navmesh_create() }
}

/// Destroy a navmesh.
///
/// # Safety
/// `handle` must have been returned by `gfx_navmesh_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_destroy(handle: u64) {
    unsafe { gdx_physics::gfx_navmesh_destroy(handle) }
}

/// Add a vertex to a navmesh. Returns the vertex index.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_add_vertex(handle: u64, x: f32, y: f32, z: f32) -> i32 {
    unsafe { gdx_physics::gfx_navmesh_add_vertex(handle, x, y, z) }
}

/// Add a polygon to a navmesh. Returns the polygon index.
///
/// # Safety
/// `handle` must be valid. `vertex_indices` must be valid for `vertex_count` elements.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_add_polygon(
    handle: u64,
    vertex_indices: *const u32,
    vertex_count: u32,
) -> i32 {
    unsafe { gdx_physics::gfx_navmesh_add_polygon(handle, vertex_indices, vertex_count) }
}

/// Add an adjacency edge between two polygons.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_add_adjacency(
    handle: u64,
    poly_a: u32,
    poly_b: u32,
    va: u32,
    vb: u32,
) -> i32 {
    unsafe { gdx_physics::gfx_navmesh_add_adjacency(handle, poly_a, poly_b, va, vb) }
}

/// Find a path from `start_polygon` to `end_polygon` using A*.
///
/// # Safety
/// `handle`, `out_waypoints` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_find_path(
    handle: u64,
    start_polygon: u32,
    end_polygon: u32,
    out_waypoints: *mut NavPathPoint,
    max_waypoints: i32,
) -> i32 {
    unsafe {
        gdx_physics::gfx_navmesh_find_path(
            handle,
            start_polygon,
            end_polygon,
            out_waypoints as *mut gdx_physics::NavPathPoint,
            max_waypoints,
        )
    }
}

/// Clear all polygons and vertices from a navmesh (reset).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_clear(handle: u64) -> i32 {
    unsafe { gdx_physics::gfx_navmesh_clear(handle) }
}

/// Get polygon count in a navmesh (validity check).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_navmesh_polygon_count(handle: u64) -> i32 {
    unsafe { gdx_physics::gfx_navmesh_polygon_count(handle) }
}

// ---------------------------------------------------------------------------
// Physics broadphase (BVH) FFI wrappers.
// ---------------------------------------------------------------------------

/// An axis-aligned bounding box (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Aabb {
    pub min_x: f32,
    pub min_y: f32,
    pub min_z: f32,
    pub max_x: f32,
    pub max_y: f32,
    pub max_z: f32,
}

/// A ray cast hit (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RayHit {
    pub payload: u64,
    pub t: f32,
    pub normal_x: f32,
    pub normal_y: f32,
    pub normal_z: f32,
}

/// Create a BVH broadphase.
///
/// # Safety
/// Caller must eventually call `gfx_bvh_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_create() -> u64 {
    unsafe { gdx_physics::gfx_bvh_create() }
}

/// Destroy a BVH broadphase.
///
/// # Safety
/// `handle` must have been returned by `gfx_bvh_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_destroy(handle: u64) {
    unsafe { gdx_physics::gfx_bvh_destroy(handle) }
}

/// Insert an AABB with a user payload. Returns proxy id or negative error.
///
/// # Safety
/// `aabb` must be a valid readable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_insert(handle: u64, aabb: *const Aabb, payload: u64) -> i32 {
    unsafe { gdx_physics::gfx_bvh_insert(handle, aabb as *const gdx_physics::Aabb, payload) }
}

/// Remove a proxy id previously returned by `gfx_bvh_insert`.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_remove(handle: u64, proxy_id: u32) -> i32 {
    unsafe { gdx_physics::gfx_bvh_remove(handle, proxy_id) }
}

/// Query all payloads whose AABB intersects `aabb`.
///
/// # Safety
/// `aabb` must be valid; `out_payloads` must be valid for `max` entries.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_query_aabb(
    handle: u64,
    aabb: *const Aabb,
    out_payloads: *mut u64,
    max: u32,
) -> i32 {
    unsafe {
        gdx_physics::gfx_bvh_query_aabb(handle, aabb as *const gdx_physics::Aabb, out_payloads, max)
    }
}

/// Ray cast against the BVH. Returns 1 and fills `out_hit` on hit, 0 on miss.
///
/// # Safety
/// `out_hit` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_ray_cast(
    handle: u64,
    ox: f32,
    oy: f32,
    oz: f32,
    dx: f32,
    dy: f32,
    dz: f32,
    max_dist: f32,
    out_hit: *mut RayHit,
) -> i32 {
    unsafe {
        gdx_physics::gfx_bvh_ray_cast(
            handle,
            ox,
            oy,
            oz,
            dx,
            dy,
            dz,
            max_dist,
            out_hit as *mut gdx_physics::RayHit,
        )
    }
}

/// Number of leaves (inserted AABBs) in the BVH.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_bvh_leaf_count(handle: u64) -> i32 {
    unsafe { gdx_physics::gfx_bvh_leaf_count(handle) }
}

// ---------------------------------------------------------------------------
// Rigid-body world FFI wrappers.
// ---------------------------------------------------------------------------

/// Body creation descriptor (POD). mass <= 0 means static.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BodyDesc {
    pub shape: u32,
    pub px: f32,
    pub py: f32,
    pub pz: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub radius: f32,
    pub plane_d: f32,
    pub mass: f32,
    pub restitution: f32,
    pub friction: f32,
}

/// Body state after a step (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BodyState {
    pub px: f32,
    pub py: f32,
    pub pz: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
}

/// Create a physics world.
///
/// # Safety
/// Caller must eventually call `gfx_pworld_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_create() -> u64 {
    unsafe { gdx_physics::gfx_pworld_create() }
}

/// Destroy a physics world.
///
/// # Safety
/// `handle` must have been returned by `gfx_pworld_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_destroy(handle: u64) {
    unsafe { gdx_physics::gfx_pworld_destroy(handle) }
}

/// Set world gravity (default (0, -9.8, 0)).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_set_gravity(handle: u64, x: f32, y: f32, z: f32) -> i32 {
    unsafe { gdx_physics::gfx_pworld_set_gravity(handle, x, y, z) }
}

/// Add a body to the world. Returns body index or negative error.
///
/// # Safety
/// `desc` must be a valid readable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_add_body(handle: u64, desc: *const BodyDesc) -> i32 {
    unsafe { gdx_physics::gfx_pworld_add_body(handle, desc as *const gdx_physics::BodyDesc) }
}

/// Step the world: integrate gravity, detect contacts, solve impulses.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_step(handle: u64, dt: f32, iterations: u32) -> i32 {
    unsafe { gdx_physics::gfx_pworld_step(handle, dt, iterations) }
}

/// Read a body's state (position + velocity).
///
/// # Safety
/// `out` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_get_body(
    handle: u64,
    body_id: i32,
    out: *mut BodyState,
) -> i32 {
    unsafe { gdx_physics::gfx_pworld_get_body(handle, body_id, out as *mut gdx_physics::BodyState) }
}

/// Number of bodies in the world.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pworld_body_count(handle: u64) -> i32 {
    unsafe { gdx_physics::gfx_pworld_body_count(handle) }
}

// ---------------------------------------------------------------------------
// Crowd avoidance FFI wrappers.
// ---------------------------------------------------------------------------

/// Create a crowd-avoidance manager.
///
/// # Safety
/// Caller must eventually call `gfx_nav_avoid_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_create() -> u64 {
    unsafe { gdx_physics::gfx_nav_avoid_create() }
}

/// Destroy a crowd-avoidance manager.
///
/// # Safety
/// `handle` must have been returned by `gfx_nav_avoid_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_destroy(handle: u64) {
    unsafe { gdx_physics::gfx_nav_avoid_destroy(handle) }
}

/// Add an agent at (x, y) with collision radius and speed cap.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_add_agent(
    handle: u64,
    x: f32,
    y: f32,
    radius: f32,
    max_speed: f32,
) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_add_agent(handle, x, y, radius, max_speed) }
}

/// Set an agent's preferred velocity (from navmesh path steering).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_set_pref(
    handle: u64,
    agent_id: i32,
    vx: f32,
    vy: f32,
) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_set_pref(handle, agent_id, vx, vy) }
}

/// Set an agent's position (after the caller integrates movement).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_set_pos(handle: u64, agent_id: i32, x: f32, y: f32) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_set_pos(handle, agent_id, x, y) }
}

/// Compute avoidance velocities for all agents against a horizon (seconds).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_compute(handle: u64, horizon: f32) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_compute(handle, horizon) }
}

/// Read an agent's avoidance velocity.
///
/// # Safety
/// `out_vx` and `out_vy` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_get_velocity(
    handle: u64,
    agent_id: i32,
    out_vx: *mut f32,
    out_vy: *mut f32,
) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_get_velocity(handle, agent_id, out_vx, out_vy) }
}

/// Number of agents in the manager.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_nav_avoid_agent_count(handle: u64) -> i32 {
    unsafe { gdx_physics::gfx_nav_avoid_agent_count(handle) }
}

// ---------------------------------------------------------------------------
// Scene2D transform propagation FFI wrappers.
// ---------------------------------------------------------------------------

/// 2D transform (POD), matching Godot's Transform2D column layout:
/// x-axis (a, b), y-axis (c, d), origin (tx, ty).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Xform2D {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub tx: f32,
    pub ty: f32,
}

/// Create a Scene2D graph.
///
/// # Safety
/// Caller must eventually call `gfx_scene2d_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_create() -> u64 {
    unsafe { gdx_core::gfx_scene2d_create() }
}

/// Destroy a Scene2D graph.
///
/// # Safety
/// `handle` must have been returned by `gfx_scene2d_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_destroy(handle: u64) {
    unsafe { gdx_core::gfx_scene2d_destroy(handle) }
}

/// Add a node under `parent` (-1 for the scene root).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_add_node(handle: u64, parent: i32) -> i32 {
    unsafe { gdx_core::gfx_scene2d_add_node(handle, parent) }
}

/// Remove a node and its descendants.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_remove_node(handle: u64, node: i32) -> i32 {
    unsafe { gdx_core::gfx_scene2d_remove_node(handle, node) }
}

/// Set a node's local transform and mark it dirty.
///
/// # Safety
/// `xf` must be a valid readable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_set_local(handle: u64, node: i32, xf: *const Xform2D) -> i32 {
    unsafe { gdx_core::gfx_scene2d_set_local(handle, node, xf as *const gdx_core::Xform2D) }
}

/// Read a node's global (world) transform.
///
/// # Safety
/// `out` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_get_global(handle: u64, node: i32, out: *mut Xform2D) -> i32 {
    unsafe { gdx_core::gfx_scene2d_get_global(handle, node, out as *mut gdx_core::Xform2D) }
}

/// Propagate all dirty local transforms to globals. Returns nodes updated.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_propagate(handle: u64) -> i32 {
    unsafe { gdx_core::gfx_scene2d_propagate(handle) }
}

/// Number of live nodes in the scene.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene2d_node_count(handle: u64) -> i32 {
    unsafe { gdx_core::gfx_scene2d_node_count(handle) }
}

// ---------------------------------------------------------------------------
// Audio FFI wrappers.
// ---------------------------------------------------------------------------

/// Create an audio buffer with the given sample data (interleaved float32).
///
/// # Safety
/// `data` must be valid for `sample_count * channels` floats.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_buffer_create(
    sample_rate: u32,
    channels: u32,
    data: *const f32,
    sample_count: u32,
) -> u64 {
    unsafe { gdx_audio::gfx_audio_buffer_create(sample_rate, channels, data, sample_count) }
}

/// Destroy an audio buffer.
///
/// # Safety
/// `handle` must have been returned by `gfx_audio_buffer_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_buffer_destroy(handle: u64) {
    unsafe { gdx_audio::gfx_audio_buffer_destroy(handle) }
}

/// Get buffer info: sample_rate, channels, sample_count.
///
/// # Safety
/// `handle` must be valid. Output pointers must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_buffer_info(
    handle: u64,
    out_sample_rate: *mut u32,
    out_channels: *mut u32,
    out_sample_count: *mut u32,
) -> i32 {
    unsafe {
        gdx_audio::gfx_audio_buffer_info(handle, out_sample_rate, out_channels, out_sample_count)
    }
}

/// Create an audio channel.
///
/// # Safety
/// Caller must eventually call `gfx_audio_channel_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_create() -> u64 {
    unsafe { gdx_audio::gfx_audio_channel_create() }
}

/// Destroy an audio channel.
///
/// # Safety
/// `handle` must have been returned by `gfx_audio_channel_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_destroy(handle: u64) {
    unsafe { gdx_audio::gfx_audio_channel_destroy(handle) }
}

/// Bind a buffer to a channel.
///
/// # Safety
/// `channel_handle` and `buffer_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_bind(channel_handle: u64, buffer_handle: u64) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_bind(channel_handle, buffer_handle) }
}

/// Set channel volume (0.0 to 1.0+).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_set_volume(handle: u64, volume: f32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_set_volume(handle, volume) }
}

/// Set channel pan (-1.0 left to 1.0 right).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_set_pan(handle: u64, pan: f32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_set_pan(handle, pan) }
}

/// Set channel pitch (1.0 = normal speed).
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_set_pitch(handle: u64, pitch: f32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_set_pitch(handle, pitch) }
}

/// Set channel looping.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_set_looping(handle: u64, looping: u32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_set_looping(handle, looping) }
}

/// Set channel playing state.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_set_playing(handle: u64, playing: u32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_set_playing(handle, playing) }
}

/// Get channel state.
///
/// # Safety
/// `handle` must be valid. `out_state` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_get_state(
    handle: u64,
    out_state: *mut AudioChannelState,
) -> i32 {
    unsafe {
        gdx_audio::gfx_audio_channel_get_state(
            handle,
            out_state as *mut gdx_audio::AudioChannelState,
        )
    }
}

/// Mix audio from all playing channels into `out_buffer` (interleaved float32 stereo).
/// `out_buffer` must hold `frame_count * 2` floats.
/// Returns the number of frames written.
///
/// # Safety
/// `out_buffer` must be valid for `frame_count * 2` floats.
#[no_mangle]
pub unsafe extern "C" fn gfx_audio_channel_mix(out_buffer: *mut f32, frame_count: u32) -> i32 {
    unsafe { gdx_audio::gfx_audio_channel_mix(out_buffer, frame_count) }
}

// ---------------------------------------------------------------------------
// Text shaping FFI wrappers.
// ---------------------------------------------------------------------------

/// A single shaped glyph (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct ShapedGlyph {
    pub glyph_id: u32,
    pub cluster: u32,
    pub x_advance: f32,
    pub y_advance: f32,
    pub x_offset: f32,
    pub y_offset: f32,
}

/// Placement of a rasterized glyph bitmap (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GlyphBitmapInfo {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

/// Scaled font metrics (POD), in pixels.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub units_per_em: f32,
}

/// A glyph packed into the glyph atlas (POD). UVs are normalized [0, 1].
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct AtlasGlyph {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

/// Load a font from memory. Returns a handle, or 0 if unusable.
///
/// # Safety
/// `data` must be valid for `len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_font_create(data: *const u8, len: usize) -> u64 {
    unsafe { gdx_text::gfx_text_font_create(data, len) }
}

/// Destroy a font handle.
///
/// # Safety
/// `handle` must have been returned by `gfx_text_font_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_font_destroy(handle: u64) {
    unsafe { gdx_text::gfx_text_font_destroy(handle) }
}

/// Shape a UTF-8 string at the given pixel size.
///
/// # Safety
/// `utf8` must be valid for `len` bytes; `out_glyphs` must be valid for
/// `max_glyphs` entries.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_shape(
    handle: u64,
    utf8: *const u8,
    len: usize,
    px_size: f32,
    out_glyphs: *mut ShapedGlyph,
    max_glyphs: u32,
) -> i32 {
    unsafe {
        gdx_text::gfx_text_shape(
            handle,
            utf8,
            len,
            px_size,
            out_glyphs as *mut gdx_text::ShapedGlyph,
            max_glyphs,
        )
    }
}

/// Rasterize one glyph as an 8-bit alpha bitmap.
///
/// # Safety
/// `out_bitmap` must be valid for `max_len` bytes; `out_info` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_glyph_rasterize(
    handle: u64,
    glyph_id: u32,
    px_size: f32,
    out_bitmap: *mut u8,
    max_len: usize,
    out_info: *mut GlyphBitmapInfo,
) -> i32 {
    unsafe {
        gdx_text::gfx_text_glyph_rasterize(
            handle,
            glyph_id,
            px_size,
            out_bitmap,
            max_len,
            out_info as *mut gdx_text::GlyphBitmapInfo,
        )
    }
}

/// Get scaled font metrics.
///
/// # Safety
/// `out_metrics` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_font_metrics(
    handle: u64,
    px_size: f32,
    out_metrics: *mut FontMetrics,
) -> i32 {
    unsafe {
        gdx_text::gfx_text_font_metrics(handle, px_size, out_metrics as *mut gdx_text::FontMetrics)
    }
}

/// Create a glyph atlas (8-bit alpha, width x height). Returns 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_text_atlas_destroy`.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_create(width: u32, height: u32) -> u64 {
    unsafe { gdx_text::gfx_text_atlas_create(width, height) }
}

/// Destroy a glyph atlas.
///
/// # Safety
/// `handle` must have been returned by `gfx_text_atlas_create`.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_destroy(handle: u64) {
    unsafe { gdx_text::gfx_text_atlas_destroy(handle) }
}

/// Reset an atlas to empty. Returns 0 on success.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_clear(handle: u64) -> i32 {
    unsafe { gdx_text::gfx_text_atlas_clear(handle) }
}

/// Get (rasterizing on first use) a glyph in the atlas.
/// Returns 1 if newly rasterized, 0 if cached, negative on error.
///
/// # Safety
/// `out_glyph` must be a valid writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_get_glyph(
    atlas_handle: u64,
    font_handle: u64,
    glyph_id: u32,
    px_size: f32,
    out_glyph: *mut AtlasGlyph,
) -> i32 {
    unsafe {
        gdx_text::gfx_text_atlas_get_glyph(
            atlas_handle,
            font_handle,
            glyph_id,
            px_size,
            out_glyph as *mut gdx_text::AtlasGlyph,
        )
    }
}

/// Copy the atlas pixel data out (8-bit alpha). Returns bytes written.
///
/// # Safety
/// `out_data` must be valid for `max_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_data(
    handle: u64,
    out_data: *mut u8,
    max_len: usize,
) -> i32 {
    unsafe { gdx_text::gfx_text_atlas_data(handle, out_data, max_len) }
}

/// Get atlas dimensions; returns 1 if dirty, 0 if clean, negative on error.
///
/// # Safety
/// `out_width` and `out_height` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_state(
    handle: u64,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    unsafe { gdx_text::gfx_text_atlas_state(handle, out_width, out_height) }
}

/// Clear the dirty flag after uploading the atlas texture.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_text_atlas_mark_clean(handle: u64) -> i32 {
    unsafe { gdx_text::gfx_text_atlas_mark_clean(handle) }
}

mod tests {
    #[allow(unused_imports)]
    use super::*;

    #[test]
    fn abi_version_is_set() {
        assert_eq!(super::gdx_abi_version(), 1);
    }

    #[test]
    fn pck_ffi_wiring() {
        // Rejects bad magic (buffer is header-sized but magic is wrong).
        let mut bad = [0xFFu8; 128];
        bad[0..4].copy_from_slice(&0xDEAD_BEEFu32.to_le_bytes());
        assert_eq!(
            unsafe { gdx_pck_parse(bad.as_ptr(), bad.len(), 21) },
            gdx_pck::PckError::BadMagic as i32
        );
        // Too short.
        let too_short = [0u8; 3];
        assert_eq!(
            unsafe { gdx_pck_parse(too_short.as_ptr(), too_short.len(), 22) },
            gdx_pck::PckError::TooShort as i32
        );
        // Lookup on an unregistered rid returns NotFound.
        let name = b"res://icon.png";
        let mut out = PckEntry {
            offset: 0,
            size: 0,
            md5: [0; 16],
            flags: 0,
            encrypted: false,
        };
        assert_eq!(
            unsafe { gdx_pck_lookup(999, name.as_ptr(), name.len(), &mut out) },
            gdx_pck::PckError::NotFound as i32
        );
        // Null path returns NotFound (no panic).
        assert_eq!(
            unsafe { gdx_pck_lookup(999, std::ptr::null::<u8>(), 0, &mut out) },
            gdx_pck::PckError::NotFound as i32
        );
    }
}
