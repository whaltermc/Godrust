/**************************************************************************/
/*  gdx_rd_ffi.h                                                          */
/**************************************************************************/
/*                         This file is part of the Godrust project.      */
/*                                                                        */
/* C ABI surface to the Rust wgpu RenderingDevice (gdx_ffi crate).        */
/* Structs mirror the #[repr(C)] PODs in rust/gdx_ffi/src/consts.rs.      */
/* Ids are allocated on the C++ side; all functions return 0 on success.  */
/**************************************************************************/

#ifndef GDX_RD_FFI_H
#define GDX_RD_FFI_H

#include <cstdint>

extern "C" {

// ---- constants (must match consts.rs) ----

enum GdxRdResource {
	GDX_RD_RESOURCE_TEXTURE = 0,
	GDX_RD_RESOURCE_SAMPLER = 1,
	GDX_RD_RESOURCE_BUFFER = 2,
	GDX_RD_RESOURCE_SHADER = 3,
	GDX_RD_RESOURCE_UNIFORM_SET = 4,
	GDX_RD_RESOURCE_RENDER_PIPELINE = 5,
	GDX_RD_RESOURCE_COMPUTE_PIPELINE = 6,
	GDX_RD_RESOURCE_FRAMEBUFFER = 7,
	GDX_RD_RESOURCE_VERTEX_ARRAY = 8,
	GDX_RD_RESOURCE_INDEX_ARRAY = 9,
};

enum GdxRdTextureType {
	GDX_RD_TEXTURE_1D = 0,
	GDX_RD_TEXTURE_2D = 1,
	GDX_RD_TEXTURE_3D = 2,
	GDX_RD_TEXTURE_CUBE = 3,
	GDX_RD_TEXTURE_1D_ARRAY = 4,
	GDX_RD_TEXTURE_2D_ARRAY = 5,
	GDX_RD_TEXTURE_CUBE_ARRAY = 6,
};

enum GdxRdUniformType {
	/* Mirrors Godot 4.1.4 RenderingDevice::UniformType. */
	GDX_RD_UNIFORM_TYPE_SAMPLER = 0,
	/* Interleaved [sampler, texture, ...] ids on the Godot side; the driver
	 * unwraps one pair per row: id = texture, id_aux = sampler. */
	GDX_RD_UNIFORM_TYPE_SAMPLER_WITH_TEXTURE = 1,
	GDX_RD_UNIFORM_TYPE_TEXTURE = 2,
	GDX_RD_UNIFORM_TYPE_IMAGE = 3,
	GDX_RD_UNIFORM_TYPE_TEXTURE_BUFFER = 4,
	GDX_RD_UNIFORM_TYPE_SAMPLER_WITH_TEXTURE_BUFFER = 5,
	GDX_RD_UNIFORM_TYPE_IMAGE_BUFFER = 6,
	GDX_RD_UNIFORM_TYPE_UNIFORM_BUFFER = 7,
	GDX_RD_UNIFORM_TYPE_STORAGE_BUFFER = 8,
	GDX_RD_UNIFORM_TYPE_INPUT_ATTACHMENT = 9,
};

enum GdxRdInitialAction {
	GDX_RD_INITIAL_ACTION_CLEAR = 0,
	GDX_RD_INITIAL_ACTION_CLEAR_REGION = 1,
	GDX_RD_INITIAL_ACTION_CLEAR_REGION_CONTINUE = 2,
	GDX_RD_INITIAL_ACTION_KEEP = 3,
	GDX_RD_INITIAL_ACTION_DROP = 4,
	GDX_RD_INITIAL_ACTION_CONTINUE = 5,
};

enum GdxRdFinalAction {
	GDX_RD_FINAL_ACTION_READ = 0,
	GDX_RD_FINAL_ACTION_DISCARD = 1,
	GDX_RD_FINAL_ACTION_CONTINUE = 2,
};

enum GdxRdShaderStage {
	GDX_RD_SHADER_STAGE_VERTEX = 0,
	GDX_RD_SHADER_STAGE_FRAGMENT = 1,
	GDX_RD_SHADER_STAGE_TESSELATION_CONTROL = 2,
	GDX_RD_SHADER_STAGE_TESSELATION_EVALUATION = 3,
	GDX_RD_SHADER_STAGE_COMPUTE = 4,
};

// Texture usage bits.
#define GDX_RD_TEXUSAGE_SAMPLING 1
#define GDX_RD_TEXUSAGE_COLOR_ATTACHMENT 2
#define GDX_RD_TEXUSAGE_DEPTH_STENCIL_ATTACHMENT 4
#define GDX_RD_TEXUSAGE_STORAGE 8
#define GDX_RD_TEXUSAGE_STORAGE_ATOMIC 16
#define GDX_RD_TEXUSAGE_COPY_SRC 32
#define GDX_RD_TEXUSAGE_COPY_DST 64
#define GDX_RD_TEXUSAGE_INPUT_ATTACHMENT 128

// Buffer usage bits.
#define GDX_RD_BUFUSAGE_VERTEX 1
#define GDX_RD_BUFUSAGE_INDEX 2
#define GDX_RD_BUFUSAGE_UNIFORM 4
#define GDX_RD_BUFUSAGE_STORAGE 8
#define GDX_RD_BUFUSAGE_COPY_SRC 16
#define GDX_RD_BUFUSAGE_COPY_DST 32
#define GDX_RD_BUFUSAGE_INDIRECT 64

#define GDX_RD_FORMAT_ID_SAME 0xFFFFFFFFu

#define GDX_RD_SAMPLER_BINDING_OFFSET 500u

// ---- FFI PODs (must match consts.rs) ----

struct GdxRdTextureFormat {
	uint32_t width;
	uint32_t height;
	uint32_t depth;
	uint32_t layers;
	uint32_t mipmaps;
	uint32_t format; // Godot DataFormat index
	uint32_t texture_type;
	uint32_t samples;
	uint32_t usage_bits;
};

struct GdxRdTextureView {
	uint32_t format; // GDX_RD_FORMAT_ID_SAME = same as parent
	uint32_t swizzle_r;
	uint32_t swizzle_g;
	uint32_t swizzle_b;
	uint32_t swizzle_a;
	uint32_t base_layer;
	uint32_t base_mip;
	uint32_t layers;
	uint32_t mipmaps;
};

struct GdxRdSamplerState {
	uint32_t min_filter;
	uint32_t mag_filter;
	uint32_t mipmap_filter;
	uint32_t repeat_u;
	uint32_t repeat_v;
	uint32_t repeat_w;
	uint32_t compare_op;
	float lod_min;
	float lod_max;
};

struct GdxRdUniformEntry {
	uint32_t uniform_type;
	uint32_t binding;
	uint64_t id;
	uint64_t id_aux;
	uint32_t array_size;
};

struct GdxRdVertexAttribute {
	uint32_t location;
	uint32_t offset;
	uint32_t format; // Godot DataFormat index
	uint32_t stride;
};

struct GdxRdStageSpirv {
	uint32_t stage;
	const uint8_t *data;
	size_t size;
};

struct GdxRdAttachmentFormat {
	uint32_t format;
	uint32_t samples;
	uint32_t usage_flags;
};

struct GdxRdSpecConstant {
	uint32_t value_u32;
	uint32_t type_bits;
	uint32_t constant_id;
	uint32_t is_bool;
	uint32_t is_float;
};

struct GdxRdColorBlendAttachment {
	uint32_t enable_blend;
	uint32_t color_blend_op;
	uint32_t src_color_blend_factor;
	uint32_t dst_color_blend_factor;
	uint32_t alpha_blend_op;
	uint32_t src_alpha_blend_factor;
	uint32_t dst_alpha_blend_factor;
	uint32_t write_r;
	uint32_t write_g;
	uint32_t write_b;
	uint32_t write_a;
};

struct GdxRdRenderPipelineDesc {
	uint64_t shader_id;
	uint64_t framebuffer_format;
	uint64_t vertex_format;
	uint32_t render_primitive;
	// PipelineRasterizationState (subset wgpu supports).
	float line_width;
	uint32_t polygon_cull_mode; // Godot PolygonCullMode
	uint32_t front_face; // Godot POLYGON_FRONT_FACE_*
	uint32_t depth_bias_mode; // 0/1 enabled
	float depth_bias_constant;
	float depth_bias_slope;
	float depth_bias_clamp;
	// PipelineMultisampleState
	uint32_t sample_count; // Godot TextureSamples
	uint32_t sample_mask;
	uint32_t enable_alpha_to_coverage;
	// PipelineDepthStencilState
	uint32_t enable_depth_test;
	uint32_t enable_depth_write;
	uint32_t depth_compare_operator; // Godot CompareOperator
	uint32_t enable_depth_range;
	float depth_range_min;
	float depth_range_max;
	uint32_t enable_stencil;
	// Stencil front then back: [op_fail, op_pass, op_depth_fail, op_compare]
	uint32_t stencil_front[4];
	uint32_t stencil_back[4];
	uint32_t stencil_reference;
	uint32_t stencil_write_mask;
	uint32_t stencil_compare_mask;
	// PipelineColorBlendState
	uint32_t enable_logic_op;
	uint32_t logic_op;
	float blend_color[4];
	uint32_t attachment_count;
	uint32_t attachments_offset;
	uint32_t dynamic_state_flags;
};

struct GdxRdDrawListParams {
	uint64_t fb_id; // 0 = screen
	uint32_t color_action; // GdxRdInitialAction
	uint32_t color_final; // GdxRdFinalAction
	uint32_t depth_initial; // GdxRdInitialAction
	uint32_t depth_final; // GdxRdFinalAction
	float clear_colors[8][4];
	float clear_depth;
	uint32_t clear_stencil;
};

// ---- device lifecycle ----

uint32_t gdx_rd_init(uint32_t platform, void *p_window, uint32_t p_width, uint32_t p_height);
void gdx_rd_destroy();
uint64_t gdx_rd_get_limit(uint32_t p_index);
uint64_t gdx_rd_get_memory_type(uint32_t p_index);
uint32_t gdx_rd_get_device_type();
uint32_t gdx_rd_get_device_name(uint8_t *p_buf, size_t p_cap);
uint32_t gdx_rd_get_pipeline_cache_uuid(uint8_t *p_buf);
uint32_t gdx_rd_get_swap_chain_ideal_formats(uint32_t *p_buf, uint32_t p_max);
uint32_t gdx_rd_set_resource_name(uint32_t p_kind, uint64_t p_id, const uint8_t *p_name, size_t p_len);
void gdx_rd_barrier();
void gdx_rd_capture_timestamp(uint32_t p_query_id);
uint64_t gdx_rd_get_captured_timestamp(uint32_t p_query_id);
uint64_t gdx_rd_get_captured_timestamps_begin();
uint64_t gdx_rd_get_captured_timestamps_end();
float gdx_rd_get_timestamp_period();

// ---- resources ----

uint32_t gdx_rd_texture_create(uint64_t p_id, const GdxRdTextureFormat *p_format, const uint8_t *p_data, size_t p_data_len);
uint32_t gdx_rd_texture_create_shared(uint64_t p_id, uint64_t p_parent, const GdxRdTextureView *p_view);
uint32_t gdx_rd_texture_update(uint64_t p_id, const uint8_t *p_data, size_t p_len, uint32_t p_x, uint32_t p_y, uint32_t p_z, uint32_t p_w, uint32_t p_h, uint32_t p_d, uint32_t p_mip, uint32_t p_layer);
uint32_t gdx_rd_texture_data_size(uint64_t p_id, uint32_t p_mip);
uint32_t gdx_rd_texture_get_data(uint64_t p_id, uint32_t p_mip, uint32_t p_layer, uint8_t *p_buf, size_t p_len);
uint32_t gdx_rd_texture_info(uint64_t p_id, uint32_t *r_w, uint32_t *r_h, uint32_t *r_depth, uint32_t *r_layers, uint32_t *r_mipmaps, uint32_t *r_format);
uint32_t gdx_rd_texture_copy(uint64_t p_from, uint64_t p_to, uint32_t p_from_x, uint32_t p_from_y, uint32_t p_from_z, uint32_t p_to_x, uint32_t p_to_y, uint32_t p_to_z, uint32_t p_width, uint32_t p_height, uint32_t p_depth, uint32_t p_src_mip, uint32_t p_dst_mip, uint32_t p_src_layer, uint32_t p_dst_layer);
uint32_t gdx_rd_texture_clear(uint64_t p_id, float p_r, float p_g, float p_b, float p_a, uint32_t p_base_mip, uint32_t p_mipmaps, uint32_t p_base_layer, uint32_t p_layers);
uint32_t gdx_rd_texture_resolve_multisample(uint64_t p_from, uint64_t p_to);

uint32_t gdx_rd_buffer_create(uint64_t p_id, uint64_t p_size, uint32_t p_usage, const uint8_t *p_data, size_t p_data_len);
uint32_t gdx_rd_buffer_update(uint64_t p_id, const uint8_t *p_data, size_t p_len, uint64_t p_offset);
uint32_t gdx_rd_buffer_clear(uint64_t p_id, float p_value, uint64_t p_offset, uint64_t p_size);
uint32_t gdx_rd_buffer_get_data(uint64_t p_id, uint8_t *p_buf, size_t p_len);
uint32_t gdx_rd_buffer_info(uint64_t p_id, uint64_t *r_size);

uint32_t gdx_rd_sampler_create(uint64_t p_id, const GdxRdSamplerState *p_state);
uint32_t gdx_rd_uniform_set_create(uint64_t p_id, const GdxRdUniformEntry *p_entries, uint32_t p_count);
uint32_t gdx_rd_fb_format_create(uint64_t p_id, const GdxRdAttachmentFormat *p_attachments, uint32_t p_count, uint32_t p_depth_format);
uint32_t gdx_rd_fb_create(uint64_t p_id, uint64_t p_format_id, const uint64_t *p_texture_ids, uint32_t p_count);
uint32_t gdx_rd_vertex_format_create(uint64_t p_id, const GdxRdVertexAttribute *p_attrs, uint32_t p_count);
uint32_t gdx_rd_vertex_array_create(uint64_t p_id, uint64_t p_format_id, const uint64_t *p_buffers, const uint64_t *p_offsets, uint32_t p_count);
uint32_t gdx_rd_index_array_create(uint64_t p_id, uint64_t p_buffer_id, uint64_t p_offset, uint32_t p_count, uint32_t p_uint32);
uint32_t gdx_rd_shader_create(uint64_t p_id, const GdxRdStageSpirv *p_stages, uint32_t p_count);
uint64_t gdx_rd_shader_vertex_input_mask(uint64_t p_id);
void gdx_rd_shader_workgroup_size(uint64_t p_id, uint32_t *r_x, uint32_t *r_y, uint32_t *r_z);

uint32_t gdx_rd_render_pipeline_create(uint64_t p_id, const GdxRdRenderPipelineDesc *p_desc, const GdxRdColorBlendAttachment *p_attachments, const GdxRdSpecConstant *p_spec, uint32_t p_spec_count);
uint32_t gdx_rd_compute_pipeline_create(uint64_t p_id, uint64_t p_shader_id, const GdxRdSpecConstant *p_spec, uint32_t p_spec_count);

// ---- lists ----

uint32_t gdx_rd_draw_list_execute(const GdxRdDrawListParams *p_params, const uint8_t *p_stream, size_t p_len);
uint32_t gdx_rd_compute_list_execute(const uint8_t *p_stream, size_t p_len);

// ---- frame ----

uint32_t gdx_rd_begin_frame();
uint32_t gdx_rd_end_frame();
uint32_t gdx_rd_swap_buffers();
uint32_t gdx_rd_sync();
uint32_t gdx_rd_resize_screen(uint32_t p_width, uint32_t p_height);
void gdx_rd_screen_size(uint32_t *r_w, uint32_t *r_h);
uint32_t gdx_rd_screen_format_id();
uint32_t gdx_rd_free(uint32_t p_kind, uint64_t p_id);

} // extern "C"

#endif // GDX_RD_FFI_H
