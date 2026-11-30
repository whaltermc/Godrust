#ifndef GDX_FFI_H
#define GDX_FFI_H

#pragma once

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdint.h>
#include <stddef.h>
#include <stdbool.h>

#define GDX_ABI_VERSION 2

/**
 * Host log callback: receives a null-terminated diagnostic string.
 */
typedef void (*GdxLogFn)(const char*);

/**
 * One PCK file entry. All fields are fixed-width PODs.
 */
typedef struct PckEntry {
  uint64_t offset;
  uint64_t size;
  uint8_t md5[16];
  uint32_t flags;
  bool encrypted;
} PckEntry;

/**
 * One resource binding of a shader (POD). Mirrors
 * `gdx_gpu::GpuBindingInfo` field-for-field; `kind`/`texture_dim` are the
 * BIND_KIND_*/TEX_DIM_* discriminants, `format` a wgpu format as u32.
 */
typedef struct GpuBindingInfo {
  uint32_t group;
  uint32_t binding;
  uint32_t kind;
  uint32_t visibility;
  uint32_t texture_dim;
  uint32_t sampler_comparison;
  uint32_t storage_access;
  uint32_t format;
} GpuBindingInfo;

/**
 * One vertex input attribute (POD). `format` is a wgpu VertexFormat as u32.
 */
typedef struct GpuVertexInput {
  uint32_t location;
  uint32_t format;
  uint32_t offset;
} GpuVertexInput;

/**
 * One fragment output (POD). `format` is a wgpu TextureFormat as u32.
 */
typedef struct GpuFragmentOutput {
  uint32_t location;
  uint32_t format;
} GpuFragmentOutput;

/**
 * One bind group entry (POD) for `gfx_bind_group_create_ex`. Exactly one of
 * `texture_handle` / `sampler_handle` / `buffer_handle` is used according to
 * the binding kind at `binding`.
 */
typedef struct GpuBindEntry {
  uint32_t binding;
  uint32_t kind;
  uint64_t texture_handle;
  uint64_t sampler_handle;
  uint64_t buffer_handle;
  uint64_t buffer_offset;
  uint64_t buffer_size;
} GpuBindEntry;

/**
 * Header of a translation blob produced by [`gfx_shader_translate`].
 */
typedef struct GdxShaderTranslationHeader {
  uint32_t total_size;
  uint32_t wgsl_offset;
  uint32_t wgsl_len;
  uint32_t names_offset;
  uint32_t names_len;
  uint32_t uniforms_offset;
  uint32_t uniforms_count;
  uint32_t textures_offset;
  uint32_t textures_count;
  uint32_t mode;
  uint32_t render_flags;
  uint32_t uniform_buffer_size;
  uint32_t flags;
} GdxShaderTranslationHeader;

/**
 * Description of one value uniform inside the material uniform buffer.
 */
typedef struct GdxShaderUniformInfo {
  uint32_t name_offset;
  uint32_t name_len;
  uint32_t type_code;
  uint32_t offset;
  uint32_t size;
  uint32_t array_size;
  uint32_t flags;
} GdxShaderUniformInfo;

/**
 * Description of one texture binding of a translated shader.
 */
typedef struct GdxShaderTextureInfo {
  uint32_t name_offset;
  uint32_t name_len;
  uint32_t type_code;
  uint32_t group;
  uint32_t binding;
  uint32_t sampler_binding;
  uint32_t flags;
} GdxShaderTextureInfo;

/**
 * Per-frame scene uniforms shared by every translated shader.
 *
 * The layout matches the `SceneUniforms` struct the translator emits in WGSL
 * (std140 uniform address space rules).
 */
typedef struct GdxSceneUniforms {
  float view[16];
  float projection[16];
  float model[16];
  float inv_model[16];
  float modelview[16];
  float inv_modelview[16];
  float view_matrix[16];
  float inv_view[16];
  float model_normal[16];
  float camera_position[4];
  float instance_transform[16];
  float instance_custom[4];
  float canvas_transform[16];
  float screen_size[4];
  int32_t instance_id;
  float time;
  float _pad[2];
} GdxSceneUniforms;

/**
 * Render pass description (POD), for render graph construction.
 */
typedef struct RenderPassDesc {
  uint32_t name_hash;
  float clear_color_r;
  float clear_color_g;
  float clear_color_b;
  float clear_color_a;
  uint32_t load_op;
  uint32_t store_op;
} RenderPassDesc;

/**
 * A single draw command (POD, sorted by material/shader/state).
 *
 * This is the canonical C-ABI layout; gdx_gpu::DrawCmd mirrors it
 * field-for-field (enforced by a compile-time size assertion below).
 * v2 adds `aux` (3D vertex stride / index-format flags for cmd_type == 100).
 */
typedef struct DrawCmd {
  uint64_t pipeline_handle;
  uint64_t bind_group_handle;
  uint64_t vertex_buffer;
  uint64_t index_buffer;
  uint32_t index_count;
  uint32_t instance_count;
  uint32_t first_index;
  int32_t vertex_offset;
  uint32_t first_instance;
  uint64_t sort_key;
  uint32_t cmd_type;
  uint32_t aux;
  float param0;
  float param1;
  float param2;
  float param3;
  float param4;
  float param5;
  float param6;
  float param7;
  float param8;
  float param9;
  uint64_t texture_handle;
  uint64_t scene_bind_group;
  uint64_t material_bind_group;
  uint64_t texture_bind_group;
  uint32_t flags;
  uint64_t shader_handle;
  uint32_t shader_flags;
} DrawCmd;

/**
 * Bounding sphere (POD) for culling.
 */
typedef struct BoundingSphere {
  float center_x;
  float center_y;
  float center_z;
  float radius;
} BoundingSphere;

/**
 * Frustum planes (6 planes: left, right, bottom, top, near, far) for culling.
 */
typedef struct FrustumPlanes {
  float planes[6][4];
} FrustumPlanes;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

uint32_t gdx_abi_version(void);

/**
 * Register the host log sink. All Rust diagnostics (including panic reports)
 * are routed through it.
 */
void gdx_set_log_callback(GdxLogFn cb);

/**
 * Initialise the Rust side. Returns 0 on success.
 */
int32_t gdx_init(void);

/**
 * Parse a PCK image. Delegates to gdx_pck::gdx_pck_parse.
 *
 * # Safety
 * `data` must be valid for reads of `len` bytes. This function does not free `data`.
 */
int32_t gdx_pck_parse(const uint8_t *data, uintptr_t len, uint64_t rid);

/**
 * Look up a path in a PCK index. Delegates to gdx_pck::gdx_pck_lookup.
 *
 * # Safety
 * `path` must be valid for reads of `len` bytes. `out` must be a valid,
 * aligned, writable pointer to a `PckEntry`.
 */
int32_t gdx_pck_lookup(uint64_t rid, const uint8_t *path, uintptr_t len, struct PckEntry *out);

/**
 * Open an fd-backed PCK source. Takes ownership of `raw_fd`.
 *
 * # Safety
 * `raw_fd` must be a valid, open file descriptor.
 */
int32_t gdx_pck_open_fd(int32_t raw_fd, uint64_t pck_offset, uint64_t file_len, uint64_t rid);

/**
 * Read bytes at `file_offset` into `dst` via pread. Returns bytes read, or
 * negative on error / not-found.
 *
 * # Safety
 * `path` and `dst` must be valid for `path_len`/`dst_len` bytes; `dst`
 * writable.
 */
int64_t gdx_pck_read_at(uint64_t rid,
                        const uint8_t *path,
                        uintptr_t path_len,
                        uint8_t *dst,
                        uintptr_t dst_len,
                        uint64_t file_offset);

/**
 * Return the size of the entry at `path`, or -2 if not found.
 *
 * # Safety
 * `path` must be valid for `path_len` bytes.
 */
int64_t gdx_pck_entry_size(uint64_t rid, const uint8_t *path, uintptr_t path_len);

/**
 * Drop the fd-backed source for `rid`.
 *
 * # Safety
 * Callers must not use `rid` after this returns.
 */
void gdx_pck_close(uint64_t rid);

/**
 * Set the AES-256 encryption key for a PCK index.
 *
 * # Safety
 * `key` must be valid for `key_len` bytes (must be 32 for AES-256).
 */
int32_t gdx_pck_set_key(uint64_t rid, const uint8_t *key, uintptr_t key_len);

/**
 * Decrypt AES-256-CFB in place. CFB mode uses the same operation for
 * encryption and decryption (XOR with keystream).
 *
 * # Safety
 * `key` must be 32 bytes, `iv` must be 16 bytes, `data` must be valid for
 * `data_len` bytes and writable.
 */
int32_t gdx_pck_aes256_cfb_decrypt(const uint8_t *key,
                                   const uint8_t *iv,
                                   uint8_t *data,
                                   uintptr_t data_len);

/**
 * Decompress raw DEFLATE data (no zlib wrapper).
 * Open a PCK by filesystem path and register it under `rid`. The file is
 * mapped read-only, so opening a pack does not copy its contents into RAM.
 *
 * # Safety
 * `path` must be valid for reads of `path_len` bytes and contain a
 * NUL-terminated-compatible filesystem path.
 */
int32_t gdx_pck_open_path(const uint8_t *path, uintptr_t path_len, uint64_t rid);

/**
 * Start opening a PCK file asynchronously in the background thread pool.
 * Returns a job handle (opaque u64) that can be used with `gdx_pck_wait_async`
 * and `gdx_pck_try_wait_async`.
 *
 * # Safety
 * `path` must be valid for reads of `path_len` bytes.
 */
uint64_t gdx_pck_open_path_async(const uint8_t *path, uintptr_t path_len, uint64_t rid);

/**
 * Wait for an async PCK job to complete.
 * Returns the result code (0 = Ok, negative = error).
 */
int32_t gdx_pck_wait_async(uint64_t job_handle);

/**
 * Try to get the result of an async PCK job without blocking.
 * Returns 1 if completed, 0 if still running, negative if error.
 */
int32_t gdx_pck_try_wait_async(uint64_t job_handle);

/**
 * Return a pointer to the bytes of the entry at `path`, without copying.
 * For unencrypted entries the pointer points straight into the mapped (or
 * caller-owned) PCK image. Encrypted entries are decrypted once and cached.
 *
 * The pointer stays valid until `gdx_pck_close` is called for `rid`.
 *
 * # Safety
 * `path` must be valid for `path_len` bytes. `out_ptr` and `out_size` must
 * be valid, writable pointers.
 */
int32_t gdx_pck_entry_view(uint64_t rid,
                           const uint8_t *path,
                           uintptr_t path_len,
                           const uint8_t **out_ptr,
                           uint64_t *out_size);

/**
 * Return a pointer to the bytes of the entry at `offset` inside the image,
 * without copying. Mirrors `gdx_pck_entry_view` but resolves by absolute
 * offset as registered with `PackedData::add_path`.
 *
 * # Safety
 * `out_ptr` and `out_size` must be valid, writable pointers.
 */
int32_t gdx_pck_entry_view_at_offset(uint64_t rid,
                                     uint64_t offset,
                                     const uint8_t **out_ptr,
                                     uint64_t *out_size);

/**
 * Number of entries in the index of `rid`, or -1 when the source is unknown.
 *
 * # Safety
 * `rid` must be a valid handle returned by a prior call to `gdx_pck_parse`,
 * `gdx_pck_open_fd`, or `gdx_pck_open_path`.
 */
int64_t gdx_pck_entry_count(uint64_t rid);

/**
 * Fetch the path and metadata of the entry at `index`.
 *
 * The path is written as raw UTF-8 bytes (no terminator). When `out_path` is
 * null or `out_path_cap` is zero, only the required length is reported in
 * `out_path_len`, so the caller can size a buffer first.
 *
 * # Safety
 * `out_path` must be writable for `out_path_cap` bytes when not null.
 * `out_path_cap` and `out_path_len` must be valid, writable pointers.
 */
int32_t gdx_pck_entry_info(uint64_t rid,
                           uint64_t index,
                           uint8_t *out_path,
                           uintptr_t *out_path_cap,
                           uintptr_t *out_path_len,
                           struct PckEntry *out_entry);

/**
 * Decompress raw DEFLATE data (no zlib wrapper).
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. `out` and `out_len` must be
 * valid, writable pointers. `*out` must be freed with `gdx_io_buffer_free`.
 */
int32_t gdx_io_deflate_decompress(const uint8_t *input,
                                  uintptr_t input_len,
                                  uint8_t **out,
                                  uintptr_t *out_len);

/**
 * Decompress gzip data (DEFLATE with gzip header/wrapper).
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. `out` and `out_len` must be
 * valid, writable pointers. `*out` must be freed with `gdx_io_buffer_free`.
 */
int32_t gdx_io_gzip_decompress(const uint8_t *input,
                               uintptr_t input_len,
                               uint8_t **out,
                               uintptr_t *out_len);

/**
 * Free a buffer previously allocated by a `gdx_io_*_decompress` call.
 *
 * # Safety
 * `ptr` must have been returned by a `gdx_io_*_decompress` call with the same
 * `len`; `ptr` must not be used after this call.
 */
void gdx_io_buffer_free(uint8_t *ptr, uintptr_t len);

/**
 * Decode a PNG image to RGBA8.
 * `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
 * `out_width` / `out_height` receive the image dimensions.
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
 * must be valid, writable pointers.
 */
int32_t gdx_io_png_decode(const uint8_t *input,
                          uintptr_t input_len,
                          uint8_t **out,
                          uintptr_t *out_len,
                          uint32_t *out_width,
                          uint32_t *out_height);

/**
 * Decode a JPEG image to RGBA8.
 * `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
 * `out_width` / `out_height` receive the image dimensions.
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
 * must be valid, writable pointers.
 */
int32_t gdx_io_jpeg_decode(const uint8_t *input,
                           uintptr_t input_len,
                           uint8_t **out,
                           uintptr_t *out_len,
                           uint32_t *out_width,
                           uint32_t *out_height);

/**
 * Decode a WAV audio file to raw PCM samples.
 * `out` receives a heap-allocated PCM buffer (must be freed with `gdx_io_buffer_free`).
 * `out_sample_rate`, `out_channels`, `out_bits_per_sample` receive format info.
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. Output pointers must be valid,
 * writable pointers.
 */
int32_t gdx_io_wav_decode(const uint8_t *input,
                          uintptr_t input_len,
                          uint8_t **out,
                          uintptr_t *out_len,
                          uint32_t *out_sample_rate,
                          uint32_t *out_channels,
                          uint32_t *out_bits_per_sample);

/**
 * Decode a BC1/BC2/BC3 compressed texture to RGBA8.
 * `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
 * `out_width` / `out_height` receive the image dimensions.
 *
 * # Safety
 * `input` must be valid for `input_len` bytes. Output pointers must be valid,
 * writable pointers. `format` must be 1 (BC1), 2 (BC2), or 3 (BC3).
 */
int32_t gdx_io_bc_decode(const uint8_t *input,
                         uintptr_t input_len,
                         uint32_t width,
                         uint32_t height,
                         uint32_t format,
                         uint8_t **out,
                         uintptr_t *out_len,
                         uint32_t *out_w,
                         uint32_t *out_h);

/**
 * Load a TTF/OTF font from memory. Returns a FontHandle or 0 on failure.
 *
 * # Safety
 * `data` must be valid for `data_len` bytes.
 */
uint64_t gdx_io_font_load(const uint8_t *data, uintptr_t data_len);

/**
 * Rasterize a glyph at `px_size` pixels. Returns an alpha mask in `out`/`out_len`.
 *
 * # Safety
 * `out`, `out_width`, `out_height` must be valid, writable pointers.
 */
int32_t gdx_io_font_rasterize(uint64_t handle,
                              uint32_t codepoint,
                              float px_size,
                              uint8_t **out,
                              uintptr_t *out_len,
                              uint32_t *out_width,
                              uint32_t *out_height);

/**
 * Free a loaded font.
 *
 * # Safety
 * `handle` must have been returned by `gdx_io_font_load`.
 */
void gdx_io_font_free(uint64_t handle);

/**
 * Create a GPU context handle (stub: wgpu instance creation deferred).
 *
 * # Safety
 * Caller must eventually call `gdx_gpu_destroy_context` with the returned handle.
 */
uint64_t gdx_gpu_create_context(void);

/**
 * Destroy a GPU context and free all associated resources.
 *
 * # Safety
 * `handle` must have been returned by `gdx_gpu_create_context`.
 */
void gdx_gpu_destroy_context(uint64_t handle);

/**
 * Create a surface slot (stub).
 *
 * # Safety
 * `gpu_handle` must have been returned by `gdx_gpu_create_context`.
 */
uint64_t gdx_gpu_create_surface(uint64_t gpu_handle, uint64_t window_ptr);

/**
 * Destroy a surface slot.
 *
 * # Safety
 * `surface_handle` must have been returned by `gdx_gpu_create_surface`.
 */
void gdx_gpu_destroy_surface(uint64_t surface_handle);

/**
 * Configure a surface (stub: stores dimensions only).
 *
 * # Safety
 * `surface_handle` and `gpu_handle` must be valid handles.
 */
int32_t gdx_gpu_configure_surface(uint64_t surface_handle,
                                  uint64_t gpu_handle,
                                  uint32_t width,
                                  uint32_t height,
                                  uint32_t format);

/**
 * Begin a frame (stub: returns surface handle).
 *
 * # Safety
 * `surface_handle` must be valid.
 */
uint64_t gdx_gpu_begin_frame(uint64_t surface_handle);

/**
 * End a frame (stub: no-op).
 *
 * # Safety
 * `surface_handle` must be valid.
 */
int32_t gdx_gpu_end_frame(uint64_t surface_handle);

/**
 * Recreate the wgpu surface from a new ANativeWindow pointer, keeping the
 * surface handle stable.
 *
 * # Safety
 * `surface_handle` must be valid; `new_window_ptr` must be a live ANativeWindow.
 */
int32_t gdx_gpu_recreate_surface(uint64_t surface_handle, uintptr_t new_window_ptr);

/**
 * Report a new surface size; the swapchain is reconfigured on the next frame.
 *
 * # Safety
 * `surface_handle` must be valid.
 */
int32_t gdx_gpu_resize_surface(uint64_t surface_handle, uint32_t width, uint32_t height);

/**
 * Set the clear color used when the renderer clears the target.
 *
 * # Safety
 * `gpu_handle` must be valid.
 */
void gdx_gpu_set_clear_color(uint64_t gpu_handle, float r, float g, float b, float a);

/**
 * Read the clear color of a context into 4 writable f32s.
 *
 * # Safety
 * `gpu_handle` must be valid; `out` must point to 4 writable f32s.
 */
int32_t gdx_gpu_get_clear_color(uint64_t gpu_handle, float *out);

/**
 * Set the WGSL disk-cache directory (called once by the host at init with a
 * writable app-cache path, e.g. user_data_dir + "/gdx_shader_cache").
 *
 * # Safety
 * `path` must be valid for `len` bytes (UTF-8, not necessarily NUL-terminated).
 */
void gdx_shader_set_cache_dir(const uint8_t *path, uintptr_t len);

/**
 * Get the wgpu Queue handle for a GPU context.
 *
 * # Safety
 * `gpu_handle` must be valid.
 */
uint64_t gdx_gpu_get_queue(uint64_t gpu_handle);

/**
 * Append a POD command to the surface's command buffer.
 *
 * # Safety
 * `surface_handle` must be valid. `cmd` must point to a valid `GfxCmdHeader`
 * followed by `header.payload_size` bytes of command payload.
 */
int32_t gfx_cmd_append(uint64_t surface_handle, const uint8_t *cmd, uintptr_t cmd_len);

/**
 * Reset (clear) the command buffer for a surface.
 *
 * # Safety
 * `surface_handle` must be valid.
 */
int32_t gfx_cmd_reset(uint64_t surface_handle);

/**
 * Execute the command buffer for a surface against the current frame.
 *
 * # Safety
 * `surface_handle` must be valid.
 */
int32_t gfx_cmd_execute(uint64_t surface_handle);

/**
 * Get the current size (in bytes) of the command buffer for a surface.
 *
 * # Safety
 * `surface_handle` must be valid.
 */
int32_t gfx_cmd_size(uint64_t surface_handle);

/**
 * Get a pointer to the command buffer data for a surface (read-only).
 * `out_len` receives the byte count.
 *
 * # Safety
 * `surface_handle` and `out_len` must be valid, writable pointers.
 */
const uint8_t *gfx_cmd_data(uint64_t surface_handle, int32_t *out_len);

/**
 * Create a wgpu ShaderModule from WGSL source.
 *
 * # Safety
 * `wgsl` must be valid UTF-8 for `wgsl_len` bytes.
 * `gpu_handle` must have been returned by `gdx_gpu_create_context`.
 */
uint64_t gfx_shader_create(uint64_t gpu_handle, const uint8_t *wgsl, uintptr_t wgsl_len);

/**
 * Destroy a shader module.
 *
 * # Safety
 * `handle` must have been returned by `gfx_shader_create`.
 */
void gfx_shader_destroy(uint64_t handle);

/**
 * Create a render pipeline from a shader module.
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid handles.
 */
uint64_t gfx_pipeline_create(uint64_t gpu_handle, uint64_t shader_handle, uint32_t surface_format);

/**
 * Destroy a render pipeline.
 *
 * # Safety
 * `handle` must have been returned by `gfx_pipeline_create`.
 */
void gfx_pipeline_destroy(uint64_t handle);

/**
 * Create a wgpu Texture.
 *
 * # Safety
 * `gpu_handle` must have been returned by `gdx_gpu_create_context`.
 */
uint64_t gfx_texture_create(uint64_t gpu_handle, uint32_t width, uint32_t height, uint32_t format);

/**
 * Upload pixel data to a texture.
 *
 * # Safety
 * `texture_handle` must be valid. `data` must be valid for `data_len` bytes.
 */
int32_t gfx_texture_upload(uint64_t texture_handle, const uint8_t *data, uintptr_t data_len);

/**
 * Destroy a texture.
 *
 * # Safety
 * `handle` must have been returned by `gfx_texture_create`.
 */
void gfx_texture_destroy(uint64_t handle);

/**
 * Create a bind group layout.
 *
 * # Safety
 * `gpu_handle` must be valid.
 */
uint64_t gfx_bind_group_layout_create(uint64_t gpu_handle);

/**
 * Destroy a bind group layout.
 *
 * # Safety
 * `handle` must have been returned by `gfx_bind_group_layout_create`.
 */
void gfx_bind_group_layout_destroy(uint64_t handle);

/**
 * Create a bind group.
 *
 * # Safety
 * `gpu_handle`, `layout_handle`, and `texture_handle` must be valid.
 * `uniform_buffer_handle` may be 0 (no uniform buffer).
 */
uint64_t gfx_bind_group_create(uint64_t gpu_handle,
                               uint64_t layout_handle,
                               uint64_t texture_handle,
                               uint64_t _sampler_handle,
                               uint64_t uniform_buffer_handle);

/**
 * Destroy a bind group.
 *
 * # Safety
 * `handle` must have been returned by `gfx_bind_group_create`.
 */
void gfx_bind_group_destroy(uint64_t handle);

/**
 * Number of entry points in a shader, or -1 on invalid handle.
 *
 * # Safety
 * `shader_handle` must be valid or 0.
 */
int32_t gfx_shader_get_entry_point_count(uint64_t shader_handle);

/**
 * Write the `index`-th entry point name (NUL-terminated) into `out_name`.
 * Returns the number of bytes needed (excluding NUL) on success, -1 on error.
 * `out_stage` receives the stage bits.
 *
 * # Safety
 * `out_name` must be valid for `buf_len` bytes; `out_stage` must be valid.
 */
int32_t gfx_shader_get_entry_point(uint64_t shader_handle,
                                   uint32_t index,
                                   uint8_t *out_name,
                                   uintptr_t buf_len,
                                   uint32_t *out_stage);

/**
 * Number of resource bindings in a shader, or -1 on invalid handle.
 *
 * # Safety
 * `shader_handle` must be valid or 0.
 */
int32_t gfx_shader_get_binding_count(uint64_t shader_handle);

/**
 * Write the `index`-th binding into `out`. Returns 0 on success, -1 on error.
 *
 * # Safety
 * `out` must be valid (writable `GpuBindingInfo`).
 */
int32_t gfx_shader_get_binding(uint64_t shader_handle, uint32_t index, struct GpuBindingInfo *out);

/**
 * Number of vertex inputs in a shader, or -1 on invalid handle.
 *
 * # Safety
 * `shader_handle` must be valid or 0.
 */
int32_t gfx_shader_get_vertex_input_count(uint64_t shader_handle);

/**
 * Write the `index`-th vertex input into `out`. Returns 0 on success, -1 on
 * error.
 *
 * # Safety
 * `out` must be valid (writable `GpuVertexInput`).
 */
int32_t gfx_shader_get_vertex_input(uint64_t shader_handle,
                                    uint32_t index,
                                    struct GpuVertexInput *out);

/**
 * Number of fragment outputs in a shader, or -1 on invalid handle.
 *
 * # Safety
 * `shader_handle` must be valid or 0.
 */
int32_t gfx_shader_get_fragment_output_count(uint64_t shader_handle);

/**
 * Write the `index`-th fragment output into `out`. Returns 0 on success, -1
 * on error.
 *
 * # Safety
 * `out` must be valid (writable `GpuFragmentOutput`).
 */
int32_t gfx_shader_get_fragment_output(uint64_t shader_handle,
                                       uint32_t index,
                                       struct GpuFragmentOutput *out);

/**
 * Build a bind group layout for `group` from a shader's interface. Returns 0
 * on error or if the group has no bindings.
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid.
 */
uint64_t gfx_bind_group_layout_create_from_shader(uint64_t gpu_handle,
                                                  uint64_t shader_handle,
                                                  uint32_t group);

/**
 * Create a bind group on `bgl_handle` binding the resources named by
 * `entries`. Returns 0 on error.
 *
 * # Safety
 * `gpu_handle` and `bgl_handle` must be valid. `entries` must point to
 * `count` valid `GpuBindEntry` values (may be null if count is 0).
 */
uint64_t gfx_bind_group_create_ex(uint64_t gpu_handle,
                                  uint64_t bgl_handle,
                                  const struct GpuBindEntry *entries,
                                  uint32_t count);

/**
 * Translate Godot Shader Language source directly into WGSL.
 *
 * `source` is the raw `.gdshader` source. The returned blob is a packed
 * translation result: a `GdxShaderTranslationHeader`, the WGSL text, the
 * uniform and texture tables and the name table. Free it with
 * `gfx_shader_buffer_free`.
 *
 * `caps_flags` carries the device capability bits.
 *
 * # Safety
 * `source` must be valid UTF-8 for `source_len` bytes.
 * `out_blob` and `out_len` must be valid, writable pointers.
 */
int32_t gfx_shader_translate(const uint8_t *source,
                             uintptr_t source_len,
                             uint32_t caps_flags,
                             uint32_t max_bind_groups,
                             uint32_t max_uniform_size,
                             uint8_t **out_blob,
                             uintptr_t *out_len);

/**
 * Copy the translation header out of a translation blob.
 *
 * # Safety
 * `blob` must point to a blob returned by [`gfx_shader_translate`] and
 * `out_header` must be a valid, writable pointer.
 */
int32_t gfx_shader_translate_header(const uint8_t *blob,
                                    uintptr_t blob_len,
                                    struct GdxShaderTranslationHeader *out_header);

/**
 * Copy one uniform entry out of a translation blob.
 *
 * # Safety
 * `blob` must point to a blob returned by [`gfx_shader_translate`] and
 * `out_info` must be a valid, writable pointer.
 */
int32_t gfx_shader_translate_uniform(const uint8_t *blob,
                                     uintptr_t blob_len,
                                     uint32_t index,
                                     struct GdxShaderUniformInfo *out_info);

/**
 * Copy one texture entry out of a translation blob.
 *
 * # Safety
 * `blob` must point to a blob returned by [`gfx_shader_translate`] and
 * `out_info` must be a valid, writable pointer.
 */
int32_t gfx_shader_translate_texture(const uint8_t *blob,
                                     uintptr_t blob_len,
                                     uint32_t index,
                                     struct GdxShaderTextureInfo *out_info);

/**
 * Copy the generated WGSL out of a translation blob.
 *
 * The WGSL is written as raw UTF-8 without a terminator; the return value is
 * the byte count written (or -1 on error).
 *
 * # Safety
 * `blob` must point to a blob returned by [`gfx_shader_translate`].
 * `out_buf` must be valid for `out_cap` bytes.
 */
int32_t gfx_shader_translate_wgsl(const uint8_t *blob,
                                  uintptr_t blob_len,
                                  uint8_t *out_buf,
                                  uintptr_t out_cap);

/**
 * Copy a name out of the name table of a translation blob.
 *
 * The name is written as raw UTF-8 without a terminator; `out_len` receives
 * the byte count written.
 *
 * # Safety
 * `blob` must point to a blob returned by [`gfx_shader_translate`].
 * `out_buf` must be valid for `out_cap` bytes.
 */
int32_t gfx_shader_translate_name(const uint8_t *blob,
                                  uintptr_t blob_len,
                                  uint32_t name_offset,
                                  uint32_t name_len,
                                  uint8_t *out_buf,
                                  uintptr_t out_cap);

/**
 * Upload the per-frame scene uniforms into a uniform buffer.
 *
 * # Safety
 * `buffer_handle` must be a valid uniform buffer. `uniforms` must point to a
 * valid `GdxSceneUniforms`.
 */
int32_t gfx_scene_uniform_write(uint64_t buffer_handle, const struct GdxSceneUniforms *uniforms);

/**
 * Create a render pipeline from a single translated shader module.
 *
 * The module carries both entry points (`vs_main` / `fs_main`).
 * `render_flags` selects the blend, depth and cull state (the render-mode
 * bits produced by the translator) and `mode` is the shader mode id
 * (0 = canvas_item, 1 = spatial).
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid.
 */
uint64_t gfx_pipeline_create_shader(uint64_t gpu_handle,
                                    uint64_t shader_handle,
                                    uint32_t surface_format,
                                    uint32_t render_flags,
                                    uint32_t mode);

/**
 * Number of bind groups the pipeline of a translated shader expects.
 *
 * Every group of the pipeline layout must be bound before a draw, even when
 * the shader declares no resources in it.
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid.
 */
uint64_t gfx_pipeline_create_shader_async(uint64_t gpu_handle,
                                          uint64_t shader_handle,
                                          uint32_t surface_format,
                                          uint32_t render_flags,
                                          uint32_t mode);

/**
 * Wait for an async pipeline creation to complete.
 *
 * Returns 0 if the handle is invalid, 1 if the pipeline was already ready,
 * or the handle if it just completed.
 *
 * # Safety
 * `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
 */
uint64_t gfx_pipeline_wait_async(uint64_t pipeline_handle);

/**
 * Check if an async pipeline is ready without blocking.
 *
 * Returns 1 if ready (and moves to main map), 0 if not ready or invalid.
 *
 * # Safety
 * `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
 */
uint32_t gfx_pipeline_try_wait_async(uint64_t pipeline_handle);

/**
 * Number of bind groups the pipeline of a translated shader expects.
 *
 * Every group of the pipeline layout must be bound before a draw, even when
 * the shader declares no resources in it.
 *
 * # Safety
 * `shader_handle` must be valid.
 */
uint32_t gfx_shader_bind_group_count(uint64_t shader_handle);

/**
 * Bind group layout a translated shader's pipeline was built with.
 *
 * Returns the layout handle for `group` (0 = scene, 1 = material,
 * 2 = textures), or 0 when the shader declares no bindings in that group.
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid.
 */
uint64_t gfx_pipeline_bind_group_layout(uint64_t gpu_handle,
                                        uint64_t shader_handle,
                                        uint32_t group);

/**
 * Bind group layout for one group of a translated shader.
 *
 * `group` is the bind group index (0 = scene, 1 = material, 2 = textures).
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid.
 */
uint64_t gfx_shader_bind_group_layout(uint64_t gpu_handle, uint64_t shader_handle, uint32_t group);

/**
 * Convert Godot GLSL shader source to WGSL via naga.
 *
 * `source` is Godot shader source (Vulkan-flavoured GLSL from ShaderCompiler).
 * `stage` is the shader stage (0=vertex, 1=fragment, 2=compute).
 * `engine_version` is used to key the disk cache (e.g. "4.1.4").
 * `out_wgsl` receives a heap-allocated buffer (freed with gfx_shader_buffer_free).
 * `out_wgsl_len` receives the byte count.
 *
 * # Safety
 * `source` must be valid UTF-8 for `source_len` bytes.
 * `engine_version` must be valid UTF-8 for `engine_version_len` bytes.
 * `out_wgsl` and `out_wgsl_len` must be valid, writable pointers.
 */
int32_t gfx_shader_convert(const uint8_t *source,
                           uintptr_t source_len,
                           uint32_t stage,
                           const uint8_t *engine_version,
                           uintptr_t engine_version_len,
                           uint8_t **out_wgsl,
                           uintptr_t *out_wgsl_len);

/**
 * Free a buffer previously allocated by gfx_shader_convert.
 *
 * # Safety
 * `ptr` must have been returned by `gfx_shader_convert` with the same `len`.
 * `ptr` must not be used after this call.
 */
void gfx_shader_buffer_free(uint8_t *ptr, uintptr_t len);

/**
 * Create a render pipeline from separate vertex and fragment shader modules.
 *
 * Real implementation: builds a wgpu RenderPipeline from the two shader
 * stages (the old single-handle version returned a fake handle without ever
 * touching the device).
 *
 * `gpu_handle` is the GPU context handle from gdx_gpu_create_context.
 * `vertex_shader_handle` / `fragment_shader_handle` are from gfx_shader_create.
 * `surface_format` is the wgpu::TextureFormat as u32.
 *
 * Returns a pipeline handle or 0 on failure.
 *
 * # Safety
 * `gpu_handle` and both shader handles must be valid.
 */
uint64_t gfx_shader_create_pipeline(uint64_t gpu_handle,
                                    uint64_t vertex_shader_handle,
                                    uint64_t fragment_shader_handle,
                                    uint32_t surface_format);

/**
 * Destroy a pipeline created by gfx_shader_create_pipeline /
 * gfx_pipeline_create_from_stages.
 *
 * # Safety
 * `handle` must have been returned by one of the pipeline-create functions.
 */
void gfx_shader_destroy_pipeline(uint64_t handle);

/**
 * Create a render graph.
 *
 * # Safety
 * Caller must eventually call `gfx_render_graph_destroy`.
 */
uint64_t gfx_render_graph_create(void);

/**
 * Destroy a render graph.
 *
 * # Safety
 * `handle` must have been returned by `gfx_render_graph_create`.
 */
void gfx_render_graph_destroy(uint64_t handle);

/**
 * Add a render pass to a render graph.
 *
 * # Safety
 * `handle` must be valid. `desc` must point to a valid `RenderPassDesc`.
 */
int32_t gfx_render_graph_add_pass(uint64_t handle, const struct RenderPassDesc *desc);

/**
 * Get the number of render passes in a graph.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_render_graph_pass_count(uint64_t handle);

/**
 * Create an empty draw list.
 *
 * # Safety
 * Caller must eventually call `gfx_draw_list_destroy`.
 */
uint64_t gfx_draw_list_create(void);

/**
 * Destroy a draw list.
 *
 * # Safety
 * `handle` must have been returned by `gfx_draw_list_create`.
 */
void gfx_draw_list_destroy(uint64_t handle);

/**
 * Append a draw command to a draw list.
 *
 * # Safety
 * `handle` and `cmd` must be valid.
 */
int32_t gfx_draw_list_append(uint64_t handle, const struct DrawCmd *cmd);

/**
 * Get the number of draw commands in a list.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_draw_list_cmd_count(uint64_t handle);

/**
 * Sort draw commands by sort_key (ascending).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_draw_list_sort(uint64_t handle);

/**
 * Execute a draw list against a surface: create pipelines, bind textures,
 * upload vertex data, record draw calls, and submit to the queue.
 *
 * # Safety
 * `draw_list_handle` and `surface_handle` must be valid.
 * `camera_uniform_buffer` may be 0 (no camera uniforms).
 */
int32_t gfx_draw_list_execute(uint64_t draw_list_handle,
                              uint64_t surface_handle,
                              uint64_t camera_uniform_buffer);

/**
 * Create a render pipeline from separate vertex and fragment shader modules.
 *
 * # Safety
 * `gpu_handle`, `vertex_shader_handle`, and `fragment_shader_handle` must be valid.
 */
uint64_t gfx_pipeline_create_from_stages(uint64_t gpu_handle,
                                         uint64_t vertex_shader_handle,
                                         uint64_t fragment_shader_handle,
                                         uint32_t surface_format);

/**
 * Create a GPU buffer.
 *
 * # Safety
 * `gpu_handle` must have been returned by `gdx_gpu_create_context`.
 */
uint64_t gfx_buffer_create(uint64_t gpu_handle, uint64_t size, uint32_t usage);

/**
 * Upload data to a GPU buffer.
 *
 * # Safety
 * `buffer_handle` must be valid. `data` must be valid for `data_len` bytes.
 */
int32_t gfx_buffer_set_data(uint64_t buffer_handle,
                            const uint8_t *data,
                            uintptr_t data_len,
                            uint64_t offset);

/**
 * Destroy a GPU buffer.
 *
 * # Safety
 * `handle` must have been returned by `gfx_buffer_create`.
 */
void gfx_buffer_destroy(uint64_t handle);

/**
 * Create a sampler.
 *
 * # Safety
 * `gpu_handle` must be valid.
 */
uint64_t gfx_sampler_create(uint64_t gpu_handle, uint32_t mag_filter, uint32_t min_filter);

/**
 * Destroy a sampler.
 *
 * # Safety
 * `handle` must have been returned by `gfx_sampler_create`.
 */
void gfx_sampler_destroy(uint64_t handle);

/**
 * Create a texture view.
 *
 * # Safety
 * `texture_handle` must be valid.
 */
uint64_t gfx_texture_view_create(uint64_t texture_handle);

/**
 * Destroy a texture view.
 *
 * # Safety
 * `handle` must have been returned by `gfx_texture_view_create`.
 */
void gfx_texture_view_destroy(uint64_t handle);

/**
 * Create a pipeline layout from bind group layouts.
 *
 * # Safety
 * `gpu_handle` must be valid. `layout_handles` must point to `count` valid bind group layout handles.
 */
uint64_t gfx_pipeline_layout_create(uint64_t gpu_handle,
                                    const uint64_t *layout_handles,
                                    uint32_t count);

/**
 * Destroy a pipeline layout.
 *
 * # Safety
 * `handle` must have been returned by `gfx_pipeline_layout_create`.
 */
void gfx_pipeline_layout_destroy(uint64_t handle);

/**
 * Set backend priority order for GPU context creation.
 *
 * # Safety
 * `priorities` must point to 3 valid `GpuBackend` values.
 */
int32_t gfx_gpu_set_backend_priority(const uint32_t *priorities);

/**
 * Get current backend priority order.
 *
 * # Safety
 * `out` must point to valid memory for 3 `GpuBackend` values.
 */
int32_t gfx_gpu_get_backend_priority(uint32_t *out);

/**
 * Create a camera.
 *
 * # Safety
 * `gpu_handle` must be valid.
 */
uint64_t gfx_camera_create(uint64_t gpu_handle);

/**
 * Destroy a camera.
 *
 * # Safety
 * `handle` must have been returned by `gfx_camera_create`.
 */
void gfx_camera_destroy(uint64_t handle);

/**
 * Set camera transform (view matrix).
 *
 * # Safety
 * `handle` must be valid. `transform` must point to 16 f32 (column-major 4x4 matrix).
 */
int32_t gfx_camera_set_transform(uint64_t handle, const float *transform);

/**
 * Set camera projection matrix.
 *
 * # Safety
 * `handle` must be valid. `projection` must point to 16 f32 (column-major 4x4 matrix).
 */
int32_t gfx_camera_set_projection(uint64_t handle, const float *projection);

/**
 * Get camera uniform data pointer and size.
 *
 * # Safety
 * `handle` must be valid. `out_data` and `out_size` must be valid pointers.
 */
int32_t gfx_camera_get_uniform(uint64_t handle, const float **out_data, uintptr_t *out_size);

/**
 * Create an empty culler.
 *
 * # Safety
 * Caller must eventually call `gfx_culler_destroy`.
 */
uint64_t gfx_culler_create(void);

/**
 * Destroy a culler.
 *
 * # Safety
 * `handle` must have been returned by `gfx_culler_create`.
 */
void gfx_culler_destroy(uint64_t handle);

/**
 * Add a bounding sphere to a culler. Returns the sphere index.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_culler_add_sphere(uint64_t handle, const struct BoundingSphere *sphere);

/**
 * Cull spheres against frustum planes. Returns count of visible spheres.
 * Writes visible indices to `out_indices` (must hold `sphere_count` ints).
 *
 * # Safety
 * `handle`, `planes`, `out_indices` must be valid.
 */
int32_t gfx_culler_cull(uint64_t handle, const struct FrustumPlanes *planes, int32_t *out_indices);

/**
 * Get sphere count in a culler.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_culler_sphere_count(uint64_t handle);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* GDX_FFI_H */
