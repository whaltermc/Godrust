//! The only crate that exports the C ABI. See docs/FFI.md.
//! PCK POD types are defined here (not re-exported) so cbindgen emits them
//! into gdx_ffi.h. They mirror gdx_pck's repr(C) types field-for-field.

pub const GDX_ABI_VERSION: u32 = 2;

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
///
/// This is the canonical C-ABI layout; gdx_gpu::DrawCmd mirrors it
/// field-for-field (enforced by a compile-time size assertion below).
/// v2 adds `aux` (3D vertex stride / index-format flags for cmd_type == 100).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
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
    pub cmd_type: u32,
    pub aux: u32,
    pub param0: f32,
    pub param1: f32,
    pub param2: f32,
    pub param3: f32,
    pub param4: f32,
    pub param5: f32,
    pub param6: f32,
    pub param7: f32,
    pub param8: f32,
    pub param9: f32,
    pub texture_handle: u64,
    pub scene_bind_group: u64,
    pub material_bind_group: u64,
    pub texture_bind_group: u64,
    pub flags: u32,
    pub shader_handle: u64,
    pub shader_flags: u32,
}

// The FFI struct and the renderer's struct must stay layout-identical; a
// field-level drift here would silently corrupt the draw path across the ABI.
const _: () = assert!(
    std::mem::size_of::<DrawCmd>() == std::mem::size_of::<gdx_gpu::DrawCmd>()
        && std::mem::align_of::<DrawCmd>() == std::mem::align_of::<gdx_gpu::DrawCmd>()
);

impl DrawCmd {
    /// Convert into the renderer's POD. Field-by-field (no pointer cast) so a
    /// layout drift fails at the compile-time assertion above instead of
    /// reading out of bounds at runtime.
    fn into_gpu(self) -> gdx_gpu::DrawCmd {
        gdx_gpu::DrawCmd {
            pipeline_handle: self.pipeline_handle,
            bind_group_handle: self.bind_group_handle,
            vertex_buffer: self.vertex_buffer,
            index_buffer: self.index_buffer,
            index_count: self.index_count,
            instance_count: self.instance_count,
            first_index: self.first_index,
            vertex_offset: self.vertex_offset,
            first_instance: self.first_instance,
            sort_key: self.sort_key,
            cmd_type: self.cmd_type,
            aux: self.aux,
            param0: self.param0,
            param1: self.param1,
            param2: self.param2,
            param3: self.param3,
            param4: self.param4,
            param5: self.param5,
            param6: self.param6,
            param7: self.param7,
            param8: self.param8,
            param9: self.param9,
            texture_handle: self.texture_handle,
            scene_bind_group: self.scene_bind_group,
            material_bind_group: self.material_bind_group,
            texture_bind_group: self.texture_bind_group,
            flags: self.flags,
            shader_handle: self.shader_handle,
            shader_flags: self.shader_flags,
        }
    }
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

/// One resource binding of a shader (POD). Mirrors
/// `gdx_gpu::GpuBindingInfo` field-for-field; `kind`/`texture_dim` are the
/// BIND_KIND_*/TEX_DIM_* discriminants, `format` a wgpu format as u32.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuBindingInfo {
    pub group: u32,
    pub binding: u32,
    pub kind: u32,
    pub visibility: u32,
    pub texture_dim: u32,
    pub sampler_comparison: u32,
    pub storage_access: u32,
    pub format: u32,
}

/// One vertex input attribute (POD). `format` is a wgpu VertexFormat as u32.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuVertexInput {
    pub location: u32,
    pub format: u32,
    pub offset: u32,
}

/// One fragment output (POD). `format` is a wgpu TextureFormat as u32.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuFragmentOutput {
    pub location: u32,
    pub format: u32,
}

/// One bind group entry (POD) for `gfx_bind_group_create_ex`. Exactly one of
/// `texture_handle` / `sampler_handle` / `buffer_handle` is used according to
/// the binding kind at `binding`.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuBindEntry {
    pub binding: u32,
    pub kind: u32,
    pub texture_handle: u64,
    pub sampler_handle: u64,
    pub buffer_handle: u64,
    pub buffer_offset: u64,
    pub buffer_size: u64,
}

// The FFI structs and the renderer's structs must stay layout-identical; a
// field-level drift here would silently corrupt the ABI.
const _: () = assert!(
    std::mem::size_of::<GpuBindingInfo>() == std::mem::size_of::<gdx_gpu::GpuBindingInfo>()
        && std::mem::align_of::<GpuBindingInfo>()
            == std::mem::align_of::<gdx_gpu::GpuBindingInfo>()
);
const _: () = assert!(
    std::mem::size_of::<GpuVertexInput>() == std::mem::size_of::<gdx_gpu::GpuVertexInput>()
        && std::mem::align_of::<GpuVertexInput>()
            == std::mem::align_of::<gdx_gpu::GpuVertexInput>()
);
const _: () = assert!(
    std::mem::size_of::<GpuFragmentOutput>() == std::mem::size_of::<gdx_gpu::GpuFragmentOutput>()
        && std::mem::align_of::<GpuFragmentOutput>()
            == std::mem::align_of::<gdx_gpu::GpuFragmentOutput>()
);
const _: () = assert!(
    std::mem::size_of::<GpuBindEntry>() == std::mem::size_of::<gdx_gpu::GpuBindEntry>()
        && std::mem::align_of::<GpuBindEntry>() == std::mem::align_of::<gdx_gpu::GpuBindEntry>()
);

impl GpuBindingInfo {
    fn from_gpu(g: gdx_gpu::GpuBindingInfo) -> Self {
        GpuBindingInfo {
            group: g.group,
            binding: g.binding,
            kind: g.kind,
            visibility: g.visibility,
            texture_dim: g.texture_dim,
            sampler_comparison: g.sampler_comparison,
            storage_access: g.storage_access,
            format: g.format,
        }
    }
}

impl GpuVertexInput {
    fn from_gpu(g: gdx_gpu::GpuVertexInput) -> Self {
        GpuVertexInput {
            location: g.location,
            format: g.format,
            offset: g.offset,
        }
    }
}

impl GpuFragmentOutput {
    fn from_gpu(g: gdx_gpu::GpuFragmentOutput) -> Self {
        GpuFragmentOutput {
            location: g.location,
            format: g.format,
        }
    }
}

impl GpuBindEntry {
    fn into_gpu(self) -> gdx_gpu::GpuBindEntry {
        gdx_gpu::GpuBindEntry {
            binding: self.binding,
            kind: self.kind,
            texture_handle: self.texture_handle,
            sampler_handle: self.sampler_handle,
            buffer_handle: self.buffer_handle,
            buffer_offset: self.buffer_offset,
            buffer_size: self.buffer_size,
        }
    }
}

#[no_mangle]
pub extern "C" fn gdx_abi_version() -> u32 {
    GDX_ABI_VERSION
}

/// Host log callback: receives a null-terminated diagnostic string.
pub type GdxLogFn = extern "C" fn(*const std::ffi::c_char);

static HOST_LOG_CB: std::sync::Mutex<Option<GdxLogFn>> = std::sync::Mutex::new(None);

fn host_log_trampoline(msg: &str) {
    let cb = match HOST_LOG_CB.lock() {
        Ok(guard) => *guard,
        Err(_) => None,
    };
    let Some(cb) = cb else { return };
    let cmsg = std::ffi::CString::new(msg)
        .unwrap_or_else(|_| std::ffi::CString::new("gdx: <message contained NUL>").unwrap());
    cb(cmsg.as_ptr());
}

/// Register the host log sink. All Rust diagnostics (including panic reports)
/// are routed through it.
#[no_mangle]
pub extern "C" fn gdx_set_log_callback(cb: GdxLogFn) {
    if let Ok(mut slot) = HOST_LOG_CB.lock() {
        *slot = Some(cb);
    }
    gdx_core::install_log_sink(host_log_trampoline);
}

/// Initialise the Rust side. Returns 0 on success.
#[no_mangle]
pub extern "C" fn gdx_init() -> i32 {
    std::panic::set_hook(Box::new(|info| {
        gdx_core::log(&format!("gdx panic: {info}"));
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
/// Open a PCK by filesystem path and register it under `rid`. The file is
/// mapped read-only, so opening a pack does not copy its contents into RAM.
///
/// # Safety
/// `path` must be valid for reads of `path_len` bytes and contain a
/// NUL-terminated-compatible filesystem path.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_open_path(path: *const u8, path_len: usize, rid: u64) -> i32 {
    unsafe { gdx_pck::gdx_pck_open_path(path, path_len, rid) }
}

/// Start opening a PCK file asynchronously in the background thread pool.
/// Returns a job handle (opaque u64) that can be used with `gdx_pck_wait_async`
/// and `gdx_pck_try_wait_async`.
///
/// # Safety
/// `path` must be valid for reads of `path_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_open_path_async(
    path: *const u8,
    path_len: usize,
    rid: u64,
) -> u64 {
    unsafe { gdx_pck::gdx_pck_open_path_async(path, path_len, rid) }
}

/// Wait for an async PCK job to complete.
/// Returns the result code (0 = Ok, negative = error).
#[no_mangle]
pub extern "C" fn gdx_pck_wait_async(job_handle: u64) -> i32 {
    gdx_pck::gdx_pck_wait_async(job_handle)
}

/// Try to get the result of an async PCK job without blocking.
/// Returns 1 if completed, 0 if still running, negative if error.
#[no_mangle]
pub extern "C" fn gdx_pck_try_wait_async(job_handle: u64) -> i32 {
    gdx_pck::gdx_pck_try_wait_async(job_handle)
}

/// Return a pointer to the bytes of the entry at `path`, without copying.
/// For unencrypted entries the pointer points straight into the mapped (or
/// caller-owned) PCK image. Encrypted entries are decrypted once and cached.
///
/// The pointer stays valid until `gdx_pck_close` is called for `rid`.
///
/// # Safety
/// `path` must be valid for `path_len` bytes. `out_ptr` and `out_size` must
/// be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_entry_view(
    rid: u64,
    path: *const u8,
    path_len: usize,
    out_ptr: *mut *const u8,
    out_size: *mut u64,
) -> i32 {
    unsafe { gdx_pck::gdx_pck_entry_view(rid, path, path_len, out_ptr, out_size) }
}

/// Return a pointer to the bytes of the entry at `offset` inside the image,
/// without copying. Mirrors `gdx_pck_entry_view` but resolves by absolute
/// offset as registered with `PackedData::add_path`.
///
/// # Safety
/// `out_ptr` and `out_size` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_entry_view_at_offset(
    rid: u64,
    offset: u64,
    out_ptr: *mut *const u8,
    out_size: *mut u64,
) -> i32 {
    unsafe { gdx_pck::gdx_pck_entry_view_at_offset(rid, offset, out_ptr, out_size) }
}

/// Number of entries in the index of `rid`, or -1 when the source is unknown.
///
/// # Safety
/// `rid` must be a valid handle returned by a prior call to `gdx_pck_parse`,
/// `gdx_pck_open_fd`, or `gdx_pck_open_path`.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_entry_count(rid: u64) -> i64 {
    unsafe { gdx_pck::gdx_pck_entry_count(rid) }
}

/// Fetch the path and metadata of the entry at `index`.
///
/// The path is written as raw UTF-8 bytes (no terminator). When `out_path` is
/// null or `out_path_cap` is zero, only the required length is reported in
/// `out_path_len`, so the caller can size a buffer first.
///
/// # Safety
/// `out_path` must be writable for `out_path_cap` bytes when not null.
/// `out_path_cap` and `out_path_len` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_pck_entry_info(
    rid: u64,
    index: u64,
    out_path: *mut u8,
    out_path_cap: *mut usize,
    out_path_len: *mut usize,
    out_entry: *mut PckEntry,
) -> i32 {
    // gdx_pck and gdx_ffi PckEntry are repr(C) with identical layout.
    unsafe {
        gdx_pck::gdx_pck_entry_info(
            rid,
            index,
            out_path,
            out_path_cap,
            out_path_len,
            out_entry as *mut gdx_pck::PckEntry,
        )
    }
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

/// Recreate the wgpu surface from a new ANativeWindow pointer, keeping the
/// surface handle stable.
///
/// # Safety
/// `surface_handle` must be valid; `new_window_ptr` must be a live ANativeWindow.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_recreate_surface(
    surface_handle: u64,
    new_window_ptr: usize,
) -> i32 {
    unsafe { gdx_gpu::gdx_gpu_recreate_surface(surface_handle, new_window_ptr) }
}

/// Report a new surface size; the swapchain is reconfigured on the next frame.
///
/// # Safety
/// `surface_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_resize_surface(
    surface_handle: u64,
    width: u32,
    height: u32,
) -> i32 {
    unsafe { gdx_gpu::gdx_gpu_resize_surface(surface_handle, width, height) }
}

/// Set the clear color used when the renderer clears the target.
///
/// # Safety
/// `gpu_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_set_clear_color(gpu_handle: u64, r: f32, g: f32, b: f32, a: f32) {
    unsafe { gdx_gpu::gdx_gpu_set_clear_color(gpu_handle, r, g, b, a) }
}

/// Read the clear color of a context into 4 writable f32s.
///
/// # Safety
/// `gpu_handle` must be valid; `out` must point to 4 writable f32s.
#[no_mangle]
pub unsafe extern "C" fn gdx_gpu_get_clear_color(gpu_handle: u64, out: *mut f32) -> i32 {
    unsafe { gdx_gpu::gdx_gpu_get_clear_color(gpu_handle, out) }
}

/// Set the WGSL disk-cache directory (called once by the host at init with a
/// writable app-cache path, e.g. user_data_dir + "/gdx_shader_cache").
///
/// # Safety
/// `path` must be valid for `len` bytes (UTF-8, not necessarily NUL-terminated).
#[no_mangle]
pub unsafe extern "C" fn gdx_shader_set_cache_dir(path: *const u8, len: usize) {
    if path.is_null() || len == 0 {
        return;
    }
    let bytes = unsafe { std::slice::from_raw_parts(path, len) };
    match std::str::from_utf8(bytes) {
        Ok(s) => gdx_shader::set_cache_dir(s.to_string()),
        Err(_) => gdx_core::log("gdx_ffi: gdx_shader_set_cache_dir got non-UTF-8 path"),
    }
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

// ---------------------------------------------------------------------------
// Shader interface introspection + extended bind group FFI wrappers.
// ---------------------------------------------------------------------------

/// Number of entry points in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_entry_point_count(shader_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_shader_get_entry_point_count(shader_handle) }
}

/// Write the `index`-th entry point name (NUL-terminated) into `out_name`.
/// Returns the number of bytes needed (excluding NUL) on success, -1 on error.
/// `out_stage` receives the stage bits.
///
/// # Safety
/// `out_name` must be valid for `buf_len` bytes; `out_stage` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_entry_point(
    shader_handle: u64,
    index: u32,
    out_name: *mut u8,
    buf_len: usize,
    out_stage: *mut u32,
) -> i32 {
    if out_name.is_null() || out_stage.is_null() {
        return -1;
    }
    unsafe {
        gdx_gpu::gfx_shader_get_entry_point(shader_handle, index, out_name, buf_len, out_stage)
    }
}

/// Number of resource bindings in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_binding_count(shader_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_shader_get_binding_count(shader_handle) }
}

/// Write the `index`-th binding into `out`. Returns 0 on success, -1 on error.
///
/// # Safety
/// `out` must be valid (writable `GpuBindingInfo`).
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_binding(
    shader_handle: u64,
    index: u32,
    out: *mut GpuBindingInfo,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let mut tmp = gdx_gpu::GpuBindingInfo {
        group: 0,
        binding: 0,
        kind: 0,
        visibility: 0,
        texture_dim: 0,
        sampler_comparison: 0,
        storage_access: 0,
        format: 0,
    };
    let rc = unsafe { gdx_gpu::gfx_shader_get_binding(shader_handle, index, &mut tmp) };
    if rc == 0 {
        unsafe { *out = GpuBindingInfo::from_gpu(tmp) };
    }
    rc
}

/// Number of vertex inputs in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_vertex_input_count(shader_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_shader_get_vertex_input_count(shader_handle) }
}

/// Write the `index`-th vertex input into `out`. Returns 0 on success, -1 on
/// error.
///
/// # Safety
/// `out` must be valid (writable `GpuVertexInput`).
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_vertex_input(
    shader_handle: u64,
    index: u32,
    out: *mut GpuVertexInput,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let mut tmp = gdx_gpu::GpuVertexInput {
        location: 0,
        format: 0,
        offset: 0,
    };
    let rc = unsafe { gdx_gpu::gfx_shader_get_vertex_input(shader_handle, index, &mut tmp) };
    if rc == 0 {
        unsafe { *out = GpuVertexInput::from_gpu(tmp) };
    }
    rc
}

/// Number of fragment outputs in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_fragment_output_count(shader_handle: u64) -> i32 {
    unsafe { gdx_gpu::gfx_shader_get_fragment_output_count(shader_handle) }
}

/// Write the `index`-th fragment output into `out`. Returns 0 on success, -1
/// on error.
///
/// # Safety
/// `out` must be valid (writable `GpuFragmentOutput`).
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_get_fragment_output(
    shader_handle: u64,
    index: u32,
    out: *mut GpuFragmentOutput,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let mut tmp = gdx_gpu::GpuFragmentOutput {
        location: 0,
        format: 0,
    };
    let rc = unsafe { gdx_gpu::gfx_shader_get_fragment_output(shader_handle, index, &mut tmp) };
    if rc == 0 {
        unsafe { *out = GpuFragmentOutput::from_gpu(tmp) };
    }
    rc
}

/// Build a bind group layout for `group` from a shader's interface. Returns 0
/// on error or if the group has no bindings.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_layout_create_from_shader(
    gpu_handle: u64,
    shader_handle: u64,
    group: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_bind_group_layout_create_from_shader(gpu_handle, shader_handle, group) }
}

/// Create a bind group on `bgl_handle` binding the resources named by
/// `entries`. Returns 0 on error.
///
/// # Safety
/// `gpu_handle` and `bgl_handle` must be valid. `entries` must point to
/// `count` valid `GpuBindEntry` values (may be null if count is 0).
#[no_mangle]
pub unsafe extern "C" fn gfx_bind_group_create_ex(
    gpu_handle: u64,
    bgl_handle: u64,
    entries: *const GpuBindEntry,
    count: u32,
) -> u64 {
    if count > 0 && entries.is_null() {
        return 0;
    }
    if count == 0 {
        return unsafe {
            gdx_gpu::gfx_bind_group_create_ex(gpu_handle, bgl_handle, std::ptr::null(), 0)
        };
    }
    let slice = unsafe { std::slice::from_raw_parts(entries, count as usize) };
    let gpu_entries: Vec<gdx_gpu::GpuBindEntry> = slice.iter().map(|e| e.into_gpu()).collect();
    unsafe {
        gdx_gpu::gfx_bind_group_create_ex(gpu_handle, bgl_handle, gpu_entries.as_ptr(), count)
    }
}

/// Per-frame scene uniforms shared by every translated shader.
///
/// The layout matches the `SceneUniforms` struct the translator emits in WGSL
/// (std140 uniform address space rules).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct GdxSceneUniforms {
    pub view: [f32; 16],
    pub projection: [f32; 16],
    pub model: [f32; 16],
    pub inv_model: [f32; 16],
    pub modelview: [f32; 16],
    pub inv_modelview: [f32; 16],
    pub view_matrix: [f32; 16],
    pub inv_view: [f32; 16],
    pub model_normal: [f32; 16],
    pub camera_position: [f32; 4],
    pub instance_transform: [f32; 16],
    pub instance_custom: [f32; 4],
    pub canvas_transform: [f32; 16],
    pub screen_size: [f32; 4],
    pub instance_id: i32,
    pub time: f32,
    pub _pad: [f32; 2],
}

const _: () = assert!(
    std::mem::size_of::<GdxSceneUniforms>()
        == std::mem::size_of::<gdx_core::shader::SceneUniforms>()
        && std::mem::align_of::<GdxSceneUniforms>()
            == std::mem::align_of::<gdx_core::shader::SceneUniforms>()
);

/// Translate Godot Shader Language source directly into WGSL.
///
/// `source` is the raw `.gdshader` source. The returned blob is a packed
/// translation result: a `GdxShaderTranslationHeader`, the WGSL text, the
/// uniform and texture tables and the name table. Free it with
/// `gfx_shader_buffer_free`.
///
/// `caps_flags` carries the device capability bits.
///
/// # Safety
/// `source` must be valid UTF-8 for `source_len` bytes.
/// `out_blob` and `out_len` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate(
    source: *const u8,
    source_len: usize,
    caps_flags: u32,
    max_bind_groups: u32,
    max_uniform_size: u32,
    out_blob: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    unsafe {
        gdx_shader::gdx_shader_translate(
            source,
            source_len,
            caps_flags,
            max_bind_groups,
            max_uniform_size,
            out_blob,
            out_len,
        )
    }
}

/// Header of a translation blob produced by [`gfx_shader_translate`].
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct GdxShaderTranslationHeader {
    pub total_size: u32,
    pub wgsl_offset: u32,
    pub wgsl_len: u32,
    pub names_offset: u32,
    pub names_len: u32,
    pub uniforms_offset: u32,
    pub uniforms_count: u32,
    pub textures_offset: u32,
    pub textures_count: u32,
    pub mode: u32,
    pub render_flags: u32,
    pub uniform_buffer_size: u32,
    pub flags: u32,
}

/// Description of one value uniform inside the material uniform buffer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct GdxShaderUniformInfo {
    pub name_offset: u32,
    pub name_len: u32,
    pub type_code: u32,
    pub offset: u32,
    pub size: u32,
    pub array_size: u32,
    pub flags: u32,
}

/// Description of one texture binding of a translated shader.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Default)]
pub struct GdxShaderTextureInfo {
    pub name_offset: u32,
    pub name_len: u32,
    pub type_code: u32,
    pub group: u32,
    pub binding: u32,
    pub sampler_binding: u32,
    pub flags: u32,
}

const _: () = assert!(
    std::mem::size_of::<GdxShaderTranslationHeader>()
        == std::mem::size_of::<gdx_shader::GdxShaderTranslationHeader>()
        && std::mem::size_of::<GdxShaderUniformInfo>()
            == std::mem::size_of::<gdx_shader::GdxShaderUniformInfo>()
        && std::mem::size_of::<GdxShaderTextureInfo>()
            == std::mem::size_of::<gdx_shader::GdxShaderTextureInfo>()
);

/// Copy the translation header out of a translation blob.
///
/// # Safety
/// `blob` must point to a blob returned by [`gfx_shader_translate`] and
/// `out_header` must be a valid, writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate_header(
    blob: *const u8,
    blob_len: usize,
    out_header: *mut GdxShaderTranslationHeader,
) -> i32 {
    if blob.is_null()
        || out_header.is_null()
        || blob_len < std::mem::size_of::<GdxShaderTranslationHeader>()
    {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(blob, blob_len) };
    let header: GdxShaderTranslationHeader =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const GdxShaderTranslationHeader) };
    unsafe { *out_header = header };
    0
}

/// Copy one uniform entry out of a translation blob.
///
/// # Safety
/// `blob` must point to a blob returned by [`gfx_shader_translate`] and
/// `out_info` must be a valid, writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate_uniform(
    blob: *const u8,
    blob_len: usize,
    index: u32,
    out_info: *mut GdxShaderUniformInfo,
) -> i32 {
    if blob.is_null() || out_info.is_null() {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(blob, blob_len) };
    let header: GdxShaderTranslationHeader =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const GdxShaderTranslationHeader) };
    let stride = std::mem::size_of::<GdxShaderUniformInfo>();
    let start = header.uniforms_offset as usize + index as usize * stride;
    if start + stride > bytes.len() {
        return -1;
    }
    let info: GdxShaderUniformInfo = unsafe {
        std::ptr::read_unaligned(bytes.as_ptr().add(start) as *const GdxShaderUniformInfo)
    };
    unsafe { *out_info = info };
    0
}

/// Copy one texture entry out of a translation blob.
///
/// # Safety
/// `blob` must point to a blob returned by [`gfx_shader_translate`] and
/// `out_info` must be a valid, writable pointer.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate_texture(
    blob: *const u8,
    blob_len: usize,
    index: u32,
    out_info: *mut GdxShaderTextureInfo,
) -> i32 {
    if blob.is_null() || out_info.is_null() {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(blob, blob_len) };
    let header: GdxShaderTranslationHeader =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const GdxShaderTranslationHeader) };
    let stride = std::mem::size_of::<GdxShaderTextureInfo>();
    let start = header.textures_offset as usize + index as usize * stride;
    if start + stride > bytes.len() {
        return -1;
    }
    let info: GdxShaderTextureInfo = unsafe {
        std::ptr::read_unaligned(bytes.as_ptr().add(start) as *const GdxShaderTextureInfo)
    };
    unsafe { *out_info = info };
    0
}

/// Copy the generated WGSL out of a translation blob.
///
/// The WGSL is written as raw UTF-8 without a terminator; the return value is
/// the byte count written (or -1 on error).
///
/// # Safety
/// `blob` must point to a blob returned by [`gfx_shader_translate`].
/// `out_buf` must be valid for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate_wgsl(
    blob: *const u8,
    blob_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
) -> i32 {
    if blob.is_null() || out_buf.is_null() {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(blob, blob_len) };
    let header: GdxShaderTranslationHeader =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const GdxShaderTranslationHeader) };
    let start = header.wgsl_offset as usize;
    let end = start + header.wgsl_len as usize;
    if end > bytes.len() {
        return -1;
    }
    let copy_len = (header.wgsl_len as usize).min(out_cap);
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().add(start), out_buf, copy_len) };
    copy_len as i32
}

/// Copy a name out of the name table of a translation blob.
///
/// The name is written as raw UTF-8 without a terminator; `out_len` receives
/// the byte count written.
///
/// # Safety
/// `blob` must point to a blob returned by [`gfx_shader_translate`].
/// `out_buf` must be valid for `out_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_translate_name(
    blob: *const u8,
    blob_len: usize,
    name_offset: u32,
    name_len: u32,
    out_buf: *mut u8,
    out_cap: usize,
) -> i32 {
    if blob.is_null() || out_buf.is_null() {
        return -1;
    }
    let bytes = unsafe { std::slice::from_raw_parts(blob, blob_len) };
    let header: GdxShaderTranslationHeader =
        unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const GdxShaderTranslationHeader) };
    let start = header.names_offset as usize + name_offset as usize;
    let end = start + name_len as usize;
    if end > bytes.len() {
        return -1;
    }
    let copy_len = (name_len as usize).min(out_cap);
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr().add(start), out_buf, copy_len) };
    copy_len as i32
}

/// Upload the per-frame scene uniforms into a uniform buffer.
///
/// # Safety
/// `buffer_handle` must be a valid uniform buffer. `uniforms` must point to a
/// valid `GdxSceneUniforms`.
#[no_mangle]
pub unsafe extern "C" fn gfx_scene_uniform_write(
    buffer_handle: u64,
    uniforms: *const GdxSceneUniforms,
) -> i32 {
    if uniforms.is_null() {
        return -1;
    }
    let bytes = unsafe {
        std::slice::from_raw_parts(
            uniforms as *const u8,
            std::mem::size_of::<GdxSceneUniforms>(),
        )
    };
    unsafe { gdx_gpu::gfx_buffer_set_data(buffer_handle, bytes.as_ptr(), bytes.len(), 0) }
}

/// Create a render pipeline from a single translated shader module.
///
/// The module carries both entry points (`vs_main` / `fs_main`).
/// `render_flags` selects the blend, depth and cull state (the render-mode
/// bits produced by the translator) and `mode` is the shader mode id
/// (0 = canvas_item, 1 = spatial).
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_create_shader(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
    render_flags: u32,
    mode: u32,
) -> u64 {
    unsafe {
        gdx_gpu::gfx_pipeline_create_shader(
            gpu_handle,
            shader_handle,
            surface_format,
            render_flags,
            mode,
        )
    }
}

/// Number of bind groups the pipeline of a translated shader expects.
///
/// Every group of the pipeline layout must be bound before a draw, even when
/// the shader declares no resources in it.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_create_shader_async(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
    render_flags: u32,
    mode: u32,
) -> u64 {
    unsafe {
        gdx_gpu::gfx_pipeline_create_shader_async(
            gpu_handle,
            shader_handle,
            surface_format,
            render_flags,
            mode,
        )
    }
}

/// Wait for an async pipeline creation to complete.
///
/// Returns 0 if the handle is invalid, 1 if the pipeline was already ready,
/// or the handle if it just completed.
///
/// # Safety
/// `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_wait_async(pipeline_handle: u64) -> u64 {
    unsafe { gdx_gpu::gfx_pipeline_wait_async(pipeline_handle) }
}

/// Check if an async pipeline is ready without blocking.
///
/// Returns 1 if ready (and moves to main map), 0 if not ready or invalid.
///
/// # Safety
/// `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_try_wait_async(pipeline_handle: u64) -> u32 {
    unsafe { gdx_gpu::gfx_pipeline_try_wait_async(pipeline_handle) }
}

/// Number of bind groups the pipeline of a translated shader expects.
///
/// Every group of the pipeline layout must be bound before a draw, even when
/// the shader declares no resources in it.
///
/// # Safety
/// `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_bind_group_count(shader_handle: u64) -> u32 {
    unsafe { gdx_gpu::gfx_shader_bind_group_count(shader_handle) }
}

/// Bind group layout a translated shader's pipeline was built with.
///
/// Returns the layout handle for `group` (0 = scene, 1 = material,
/// 2 = textures), or 0 when the shader declares no bindings in that group.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_pipeline_bind_group_layout(
    gpu_handle: u64,
    shader_handle: u64,
    group: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_pipeline_bind_group_layout(gpu_handle, shader_handle, group) }
}

/// Bind group layout for one group of a translated shader.
///
/// `group` is the bind group index (0 = scene, 1 = material, 2 = textures).
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_bind_group_layout(
    gpu_handle: u64,
    shader_handle: u64,
    group: u32,
) -> u64 {
    unsafe { gdx_gpu::gfx_bind_group_layout_create_from_shader(gpu_handle, shader_handle, group) }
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

/// Create a render pipeline from separate vertex and fragment shader modules.
///
/// Real implementation: builds a wgpu RenderPipeline from the two shader
/// stages (the old single-handle version returned a fake handle without ever
/// touching the device).
///
/// `gpu_handle` is the GPU context handle from gdx_gpu_create_context.
/// `vertex_shader_handle` / `fragment_shader_handle` are from gfx_shader_create.
/// `surface_format` is the wgpu::TextureFormat as u32.
///
/// Returns a pipeline handle or 0 on failure.
///
/// # Safety
/// `gpu_handle` and both shader handles must be valid.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_create_pipeline(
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

/// Destroy a pipeline created by gfx_shader_create_pipeline /
/// gfx_pipeline_create_from_stages.
///
/// # Safety
/// `handle` must have been returned by one of the pipeline-create functions.
#[no_mangle]
pub unsafe extern "C" fn gfx_shader_destroy_pipeline(handle: u64) {
    unsafe { gdx_gpu::gfx_pipeline_destroy(handle) }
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
    if cmd.is_null() {
        return -1;
    }
    let cmd = unsafe { (*cmd).into_gpu() };
    unsafe { gdx_gpu::gfx_draw_list_append(handle, &cmd) }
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
    unsafe {
        gdx_gpu::gfx_draw_list_execute(draw_list_handle, surface_handle, camera_uniform_buffer)
    }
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
pub unsafe extern "C" fn gfx_buffer_create(gpu_handle: u64, size: u64, usage: u32) -> u64 {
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
pub unsafe extern "C" fn gfx_camera_set_transform(handle: u64, transform: *const f32) -> i32 {
    unsafe { gdx_gpu::gfx_camera_set_transform(handle, transform) }
}

/// Set camera projection matrix.
///
/// # Safety
/// `handle` must be valid. `projection` must point to 16 f32 (column-major 4x4 matrix).
#[no_mangle]
pub unsafe extern "C" fn gfx_camera_set_projection(handle: u64, projection: *const f32) -> i32 {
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
        assert_eq!(super::gdx_abi_version(), 2);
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

    /// End-to-end check of the direct translation path: Godot Shader Language
    /// is translated to WGSL, the module is built and the renderer creates the
    /// pipeline with the shader's bind groups.
    #[test]
    fn translated_shader_builds_pipeline() {
        let source = "shader_type canvas_item;\n\
            uniform float strength : hint_range(0.0, 1.0) = 0.5;\n\
            uniform sampler2D tex : source_color;\n\
            void fragment() {\n\
                COLOR = texture(tex, UV) * strength;\n\
            }\n";
        let bytes = source.as_bytes();

        let mut blob: *mut u8 = std::ptr::null_mut();
        let mut blob_len: usize = 0;
        let rc = unsafe {
            gdx_shader::gdx_shader_translate(
                bytes.as_ptr(),
                bytes.len(),
                0,
                4,
                65536,
                &mut blob,
                &mut blob_len,
            )
        };
        assert_eq!(rc, 0, "translation failed");
        assert!(!blob.is_null());

        let mut header = GdxShaderTranslationHeader::default();
        assert_eq!(
            unsafe { gfx_shader_translate_header(blob, blob_len, &mut header) },
            0
        );
        assert_eq!(header.mode, 0, "canvas_item mode");
        assert_eq!(header.uniforms_count, 1);
        assert!(header.textures_count >= 1);
        assert!(header.uniform_buffer_size >= 16);

        let mut wgsl = vec![0u8; header.wgsl_len as usize];
        let written =
            unsafe { gfx_shader_translate_wgsl(blob, blob_len, wgsl.as_mut_ptr(), wgsl.len()) };
        assert!(written > 0);
        wgsl.truncate(written as usize);

        let gpu = unsafe { gdx_gpu::gdx_gpu_create_context() };
        assert_ne!(gpu, 0, "no GPU adapter available");

        let shader = unsafe { gdx_gpu::gfx_shader_create(gpu, wgsl.as_ptr(), wgsl.len()) };
        assert_ne!(shader, 0, "shader module creation failed");

        let pipeline =
            unsafe { gfx_pipeline_create_shader(gpu, shader, 1, header.render_flags, header.mode) };
        assert_ne!(pipeline, 0, "pipeline creation failed");

        // The shader declares scene uniforms, material uniforms and textures.
        assert_eq!(unsafe { gfx_shader_bind_group_count(shader) }, 3);
        for group in 0..3u32 {
            assert_ne!(
                unsafe { gfx_pipeline_bind_group_layout(gpu, shader, group) },
                0,
                "missing bind group layout {group}"
            );
        }

        unsafe {
            gdx_gpu::gfx_shader_destroy(shader);
            gdx_gpu::gdx_gpu_destroy_context(gpu);
        }
        unsafe { gdx_shader::gdx_shader_buffer_free(blob, blob_len) };
    }
}
