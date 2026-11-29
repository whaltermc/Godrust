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
