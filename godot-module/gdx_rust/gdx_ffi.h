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

#define GDX_ABI_VERSION 1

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

  // Inline 2D geometry parameters (interpreted based on cmd_type).
  uint32_t cmd_type;  // 0=line, 1=rect, 2=circle, 3=texture_rect, 4=primitive, 5=polygon
  float param0;       // x1 / rect_x / from_x / pos_x
  float param1;       // y1 / rect_y / from_y / pos_y
  float param2;       // x2 / rect_w / to_x / radius
  float param3;       // y2 / rect_h / to_y / thickness
  float param4;       // color.r / tile / uvs.x
  float param5;       // color.g / transpose / uvs.y
  float param6;       // color.b / src_rect.x
  float param7;       // color.a / src_rect.y
  float param8;       // src_rect.w / uvs.z
  float param9;       // src_rect.h / uvs.w
  uint64_t texture_handle;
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

/**
 * A pathfinding result waypoint (POD).
 */
typedef struct NavPathPoint {
  float x;
  float y;
  float z;
} NavPathPoint;

/**
 * An axis-aligned bounding box (POD).
 */
typedef struct Aabb {
  float min_x;
  float min_y;
  float min_z;
  float max_x;
  float max_y;
  float max_z;
} Aabb;

/**
 * A ray cast hit (POD).
 */
typedef struct RayHit {
  uint64_t payload;
  float t;
  float normal_x;
  float normal_y;
  float normal_z;
} RayHit;

/**
 * Body creation descriptor (POD). mass <= 0 means static.
 */
typedef struct BodyDesc {
  uint32_t shape;
  float px;
  float py;
  float pz;
  float vx;
  float vy;
  float vz;
  float radius;
  float plane_d;
  float mass;
  float restitution;
  float friction;
} BodyDesc;

/**
 * Body state after a step (POD).
 */
typedef struct BodyState {
  float px;
  float py;
  float pz;
  float vx;
  float vy;
  float vz;
} BodyState;

/**
 * 2D transform (POD), matching Godot's Transform2D column layout:
 * x-axis (a, b), y-axis (c, d), origin (tx, ty).
 */
typedef struct Xform2D {
  float a;
  float b;
  float c;
  float d;
  float tx;
  float ty;
} Xform2D;

/**
 * Audio channel state (POD).
 */
typedef struct AudioChannelState {
  float volume;
  float pan;
  float pitch;
  uint32_t looping;
  uint32_t playing;
} AudioChannelState;

/**
 * A single shaped glyph (POD).
 */
typedef struct ShapedGlyph {
  uint32_t glyph_id;
  uint32_t cluster;
  float x_advance;
  float y_advance;
  float x_offset;
  float y_offset;
} ShapedGlyph;

/**
 * Placement of a rasterized glyph bitmap (POD).
 */
typedef struct GlyphBitmapInfo {
  uint32_t width;
  uint32_t height;
  int32_t left;
  int32_t top;
} GlyphBitmapInfo;

/**
 * Scaled font metrics (POD), in pixels.
 */
typedef struct FontMetrics {
  float ascent;
  float descent;
  float line_gap;
  float units_per_em;
} FontMetrics;

/**
 * A glyph packed into the glyph atlas (POD). UVs are normalized [0, 1].
 */
typedef struct AtlasGlyph {
  float u0;
  float v0;
  float u1;
  float v1;
  uint32_t width;
  uint32_t height;
  int32_t left;
  int32_t top;
} AtlasGlyph;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

uint32_t gdx_abi_version(void);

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
 */
uint64_t gfx_bind_group_create(uint64_t gpu_handle,
                               uint64_t layout_handle,
                               uint64_t texture_handle,
                               uint64_t sampler_handle,
                               uint64_t uniform_buffer_handle);

/**
 * Destroy a bind group.
 *
 * # Safety
 * `handle` must have been returned by `gfx_bind_group_create`.
 */
void gfx_bind_group_destroy(uint64_t handle);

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
 * Create a render pipeline from a compiled shader module.
 *
 * `gpu_handle` is the GPU context handle from gdx_gpu_create_context.
 * `shader_handle` is from gfx_shader_create.
 * `surface_format` is the wgpu::TextureFormat as u32.
 *
 * Returns a pipeline handle or 0 on failure.
 *
 * # Safety
 * `gpu_handle` and `shader_handle` must be valid handles.
 */
uint64_t gfx_shader_create_pipeline(uint64_t gpu_handle,
                                    uint64_t shader_handle,
                                    uint32_t surface_format);

/**
 * Destroy a pipeline.
 *
 * # Safety
 * `handle` must have been returned by `gfx_shader_create_pipeline`.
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
 */
int32_t gfx_draw_list_execute(uint64_t draw_list_handle, uint64_t surface_handle, uint64_t camera_uniform_buffer);

/**
 * Create a render pipeline from separate vertex and fragment shader modules.
 *
 * # Safety
 * `gpu_handle`, `vertex_shader_handle`, and `fragment_shader_handle` must be valid.
 */
uint64_t gfx_pipeline_create_from_stages(
    uint64_t gpu_handle,
    uint64_t vertex_shader_handle,
    uint64_t fragment_shader_handle,
    uint32_t surface_format
);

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
int32_t gfx_buffer_set_data(uint64_t buffer_handle, const uint8_t *data, uintptr_t data_len, uintptr_t offset);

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
uint64_t gfx_pipeline_layout_create(uint64_t gpu_handle, const uint64_t *layout_handles, uint32_t count);

/**
 * Destroy a pipeline layout.
 *
 * # Safety
 * `handle` must have been returned by `gfx_pipeline_layout_create`.
 */
void gfx_pipeline_layout_destroy(uint64_t handle);

/**
 * GPU backend preference.
 */
typedef enum GpuBackend {
  GPU_BACKEND_VULKAN = 0,
  GPU_BACKEND_GLES = 1,
  GPU_BACKEND_GL = 2,
  GPU_BACKEND_AUTO = 3,
} GpuBackend;

/**
 * Set backend priority order for GPU context creation.
 *
 * # Safety
 * `priorities` must point to 3 valid GpuBackend values.
 */
int32_t gfx_gpu_set_backend_priority(const GpuBackend *priorities);

/**
 * Get current backend priority order.
 *
 * # Safety
 * `out` must point to valid memory for 3 GpuBackend values.
 */
int32_t gfx_gpu_get_backend_priority(GpuBackend *out);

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

/**
 * Create a new navmesh.
 *
 * # Safety
 * Caller must eventually call `gfx_navmesh_destroy`.
 */
uint64_t gfx_navmesh_create(void);

/**
 * Destroy a navmesh.
 *
 * # Safety
 * `handle` must have been returned by `gfx_navmesh_create`.
 */
void gfx_navmesh_destroy(uint64_t handle);

/**
 * Add a vertex to a navmesh. Returns the vertex index.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_navmesh_add_vertex(uint64_t handle, float x, float y, float z);

/**
 * Add a polygon to a navmesh. Returns the polygon index.
 *
 * # Safety
 * `handle` must be valid. `vertex_indices` must be valid for `vertex_count` elements.
 */
int32_t gfx_navmesh_add_polygon(uint64_t handle,
                                const uint32_t *vertex_indices,
                                uint32_t vertex_count);

/**
 * Add an adjacency edge between two polygons.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_navmesh_add_adjacency(uint64_t handle,
                                  uint32_t poly_a,
                                  uint32_t poly_b,
                                  uint32_t va,
                                  uint32_t vb);

/**
 * Find a path from `start_polygon` to `end_polygon` using A*.
 *
 * # Safety
 * `handle`, `out_waypoints` must be valid.
 */
int32_t gfx_navmesh_find_path(uint64_t handle,
                              uint32_t start_polygon,
                              uint32_t end_polygon,
                              struct NavPathPoint *out_waypoints,
                              int32_t max_waypoints);

/**
 * Clear all polygons and vertices from a navmesh (reset).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_navmesh_clear(uint64_t handle);

/**
 * Get polygon count in a navmesh (validity check).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_navmesh_polygon_count(uint64_t handle);

/**
 * Create a BVH broadphase.
 *
 * # Safety
 * Caller must eventually call `gfx_bvh_destroy`.
 */
uint64_t gfx_bvh_create(void);

/**
 * Destroy a BVH broadphase.
 *
 * # Safety
 * `handle` must have been returned by `gfx_bvh_create`.
 */
void gfx_bvh_destroy(uint64_t handle);

/**
 * Insert an AABB with a user payload. Returns proxy id or negative error.
 *
 * # Safety
 * `aabb` must be a valid readable pointer.
 */
int32_t gfx_bvh_insert(uint64_t handle, const struct Aabb *aabb, uint64_t payload);

/**
 * Remove a proxy id previously returned by `gfx_bvh_insert`.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_bvh_remove(uint64_t handle, uint32_t proxy_id);

/**
 * Query all payloads whose AABB intersects `aabb`.
 *
 * # Safety
 * `aabb` must be valid; `out_payloads` must be valid for `max` entries.
 */
int32_t gfx_bvh_query_aabb(uint64_t handle,
                           const struct Aabb *aabb,
                           uint64_t *out_payloads,
                           uint32_t max);

/**
 * Ray cast against the BVH. Returns 1 and fills `out_hit` on hit, 0 on miss.
 *
 * # Safety
 * `out_hit` must be a valid writable pointer.
 */
int32_t gfx_bvh_ray_cast(uint64_t handle,
                         float ox,
                         float oy,
                         float oz,
                         float dx,
                         float dy,
                         float dz,
                         float max_dist,
                         struct RayHit *out_hit);

/**
 * Number of leaves (inserted AABBs) in the BVH.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_bvh_leaf_count(uint64_t handle);

/**
 * Create a physics world.
 *
 * # Safety
 * Caller must eventually call `gfx_pworld_destroy`.
 */
uint64_t gfx_pworld_create(void);

/**
 * Destroy a physics world.
 *
 * # Safety
 * `handle` must have been returned by `gfx_pworld_create`.
 */
void gfx_pworld_destroy(uint64_t handle);

/**
 * Set world gravity (default (0, -9.8, 0)).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_pworld_set_gravity(uint64_t handle, float x, float y, float z);

/**
 * Add a body to the world. Returns body index or negative error.
 *
 * # Safety
 * `desc` must be a valid readable pointer.
 */
int32_t gfx_pworld_add_body(uint64_t handle, const struct BodyDesc *desc);

/**
 * Step the world: integrate gravity, detect contacts, solve impulses.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_pworld_step(uint64_t handle, float dt, uint32_t iterations);

/**
 * Read a body's state (position + velocity).
 *
 * # Safety
 * `out` must be a valid writable pointer.
 */
int32_t gfx_pworld_get_body(uint64_t handle, int32_t body_id, struct BodyState *out);

/**
 * Number of bodies in the world.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_pworld_body_count(uint64_t handle);

/**
 * Create a crowd-avoidance manager.
 *
 * # Safety
 * Caller must eventually call `gfx_nav_avoid_destroy`.
 */
uint64_t gfx_nav_avoid_create(void);

/**
 * Destroy a crowd-avoidance manager.
 *
 * # Safety
 * `handle` must have been returned by `gfx_nav_avoid_create`.
 */
void gfx_nav_avoid_destroy(uint64_t handle);

/**
 * Add an agent at (x, y) with collision radius and speed cap.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_nav_avoid_add_agent(uint64_t handle, float x, float y, float radius, float max_speed);

/**
 * Set an agent's preferred velocity (from navmesh path steering).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_nav_avoid_set_pref(uint64_t handle, int32_t agent_id, float vx, float vy);

/**
 * Set an agent's position (after the caller integrates movement).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_nav_avoid_set_pos(uint64_t handle, int32_t agent_id, float x, float y);

/**
 * Compute avoidance velocities for all agents against a horizon (seconds).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_nav_avoid_compute(uint64_t handle, float horizon);

/**
 * Read an agent's avoidance velocity.
 *
 * # Safety
 * `out_vx` and `out_vy` must be valid writable pointers.
 */
int32_t gfx_nav_avoid_get_velocity(uint64_t handle, int32_t agent_id, float *out_vx, float *out_vy);

/**
 * Number of agents in the manager.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_nav_avoid_agent_count(uint64_t handle);

/**
 * Create a Scene2D graph.
 *
 * # Safety
 * Caller must eventually call `gfx_scene2d_destroy`.
 */
uint64_t gfx_scene2d_create(void);

/**
 * Destroy a Scene2D graph.
 *
 * # Safety
 * `handle` must have been returned by `gfx_scene2d_create`.
 */
void gfx_scene2d_destroy(uint64_t handle);

/**
 * Add a node under `parent` (-1 for the scene root).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_scene2d_add_node(uint64_t handle, int32_t parent);

/**
 * Remove a node and its descendants.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_scene2d_remove_node(uint64_t handle, int32_t node);

/**
 * Set a node's local transform and mark it dirty.
 *
 * # Safety
 * `xf` must be a valid readable pointer.
 */
int32_t gfx_scene2d_set_local(uint64_t handle, int32_t node, const struct Xform2D *xf);

/**
 * Read a node's global (world) transform.
 *
 * # Safety
 * `out` must be a valid writable pointer.
 */
int32_t gfx_scene2d_get_global(uint64_t handle, int32_t node, struct Xform2D *out);

/**
 * Propagate all dirty local transforms to globals. Returns nodes updated.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_scene2d_propagate(uint64_t handle);

/**
 * Number of live nodes in the scene.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_scene2d_node_count(uint64_t handle);

/**
 * Create an audio buffer with the given sample data (interleaved float32).
 *
 * # Safety
 * `data` must be valid for `sample_count * channels` floats.
 */
uint64_t gfx_audio_buffer_create(uint32_t sample_rate,
                                 uint32_t channels,
                                 const float *data,
                                 uint32_t sample_count);

/**
 * Destroy an audio buffer.
 *
 * # Safety
 * `handle` must have been returned by `gfx_audio_buffer_create`.
 */
void gfx_audio_buffer_destroy(uint64_t handle);

/**
 * Get buffer info: sample_rate, channels, sample_count.
 *
 * # Safety
 * `handle` must be valid. Output pointers must be valid.
 */
int32_t gfx_audio_buffer_info(uint64_t handle,
                              uint32_t *out_sample_rate,
                              uint32_t *out_channels,
                              uint32_t *out_sample_count);

/**
 * Create an audio channel.
 *
 * # Safety
 * Caller must eventually call `gfx_audio_channel_destroy`.
 */
uint64_t gfx_audio_channel_create(void);

/**
 * Destroy an audio channel.
 *
 * # Safety
 * `handle` must have been returned by `gfx_audio_channel_create`.
 */
void gfx_audio_channel_destroy(uint64_t handle);

/**
 * Bind a buffer to a channel.
 *
 * # Safety
 * `channel_handle` and `buffer_handle` must be valid.
 */
int32_t gfx_audio_channel_bind(uint64_t channel_handle, uint64_t buffer_handle);

/**
 * Set channel volume (0.0 to 1.0+).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_audio_channel_set_volume(uint64_t handle, float volume);

/**
 * Set channel pan (-1.0 left to 1.0 right).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_audio_channel_set_pan(uint64_t handle, float pan);

/**
 * Set channel pitch (1.0 = normal speed).
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_audio_channel_set_pitch(uint64_t handle, float pitch);

/**
 * Set channel looping.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_audio_channel_set_looping(uint64_t handle, uint32_t looping);

/**
 * Set channel playing state.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_audio_channel_set_playing(uint64_t handle, uint32_t playing);

/**
 * Get channel state.
 *
 * # Safety
 * `handle` must be valid. `out_state` must be a valid writable pointer.
 */
int32_t gfx_audio_channel_get_state(uint64_t handle, struct AudioChannelState *out_state);

/**
 * Mix audio from all playing channels into `out_buffer` (interleaved float32 stereo).
 * `out_buffer` must hold `frame_count * 2` floats.
 * Returns the number of frames written.
 *
 * # Safety
 * `out_buffer` must be valid for `frame_count * 2` floats.
 */
int32_t gfx_audio_channel_mix(float *out_buffer, uint32_t frame_count);

/**
 * Load a font from memory. Returns a handle, or 0 if unusable.
 *
 * # Safety
 * `data` must be valid for `len` bytes.
 */
uint64_t gfx_text_font_create(const uint8_t *data, uintptr_t len);

/**
 * Destroy a font handle.
 *
 * # Safety
 * `handle` must have been returned by `gfx_text_font_create`.
 */
void gfx_text_font_destroy(uint64_t handle);

/**
 * Shape a UTF-8 string at the given pixel size.
 *
 * # Safety
 * `utf8` must be valid for `len` bytes; `out_glyphs` must be valid for
 * `max_glyphs` entries.
 */
int32_t gfx_text_shape(uint64_t handle,
                       const uint8_t *utf8,
                       uintptr_t len,
                       float px_size,
                       struct ShapedGlyph *out_glyphs,
                       uint32_t max_glyphs);

/**
 * Rasterize one glyph as an 8-bit alpha bitmap.
 *
 * # Safety
 * `out_bitmap` must be valid for `max_len` bytes; `out_info` must be valid.
 */
int32_t gfx_text_glyph_rasterize(uint64_t handle,
                                 uint32_t glyph_id,
                                 float px_size,
                                 uint8_t *out_bitmap,
                                 uintptr_t max_len,
                                 struct GlyphBitmapInfo *out_info);

/**
 * Get scaled font metrics.
 *
 * # Safety
 * `out_metrics` must be a valid writable pointer.
 */
int32_t gfx_text_font_metrics(uint64_t handle, float px_size, struct FontMetrics *out_metrics);

/**
 * Create a glyph atlas (8-bit alpha, width x height). Returns 0 on failure.
 *
 * # Safety
 * Caller must eventually call `gfx_text_atlas_destroy`.
 */
uint64_t gfx_text_atlas_create(uint32_t width, uint32_t height);

/**
 * Destroy a glyph atlas.
 *
 * # Safety
 * `handle` must have been returned by `gfx_text_atlas_create`.
 */
void gfx_text_atlas_destroy(uint64_t handle);

/**
 * Reset an atlas to empty. Returns 0 on success.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_text_atlas_clear(uint64_t handle);

/**
 * Get (rasterizing on first use) a glyph in the atlas.
 * Returns 1 if newly rasterized, 0 if cached, negative on error.
 *
 * # Safety
 * `out_glyph` must be a valid writable pointer.
 */
int32_t gfx_text_atlas_get_glyph(uint64_t atlas_handle,
                                 uint64_t font_handle,
                                 uint32_t glyph_id,
                                 float px_size,
                                 struct AtlasGlyph *out_glyph);

/**
 * Copy the atlas pixel data out (8-bit alpha). Returns bytes written.
 *
 * # Safety
 * `out_data` must be valid for `max_len` bytes.
 */
int32_t gfx_text_atlas_data(uint64_t handle, uint8_t *out_data, uintptr_t max_len);

/**
 * Get atlas dimensions; returns 1 if dirty, 0 if clean, negative on error.
 *
 * # Safety
 * `out_width` and `out_height` must be valid writable pointers.
 */
int32_t gfx_text_atlas_state(uint64_t handle, uint32_t *out_width, uint32_t *out_height);

/**
 * Clear the dirty flag after uploading the atlas texture.
 *
 * # Safety
 * `handle` must be valid.
 */
int32_t gfx_text_atlas_mark_clean(uint64_t handle);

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

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* GDX_FFI_H */
