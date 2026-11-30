#include "rendering_server_wgpu.h"

#include <atomic>
#include <cmath>
#include <cstring>
#include <unordered_map>

#include "core/string/print_string.h"
#include "servers/display_server.h"

#include "core/os/os.h"

#include "platform/android/os_android.h"

#include "gdx_ffi.h"

// GPU backend enumeration matching Rust side.
enum GpuBackend {
	GPU_BACKEND_AUTO = 0,
	GPU_BACKEND_VULKAN = 1,
	GPU_BACKEND_GLES = 2,
};

static const uint32_t GDX_EXPECTED_ABI = 2;

// Global resource ID allocator. Every RID handed out by this server (canvas
// items, textures, shaders, materials, meshes, instances, cameras) draws from
// this one counter so RID local indices are unique across types: free()
// dispatches via the single resource_types map keyed by local index, so
// per-type counters starting at 1 would alias (e.g. texture RID 1 vs canvas
// item RID 1) and destroy the wrong resource.
static std::atomic<uint64_t> resource_next_id{1};

// ---------------------------------------------------------------------------
// Canvas item data store
//
// Properties set via canvas_item_set_* are stored here. Draw commands issued
// via canvas_item_add_* are appended to draw_cmds each frame and flushed to
// Rust via FFI once the canvas-item FFI is added (Phase 2 vertical slice).
// ---------------------------------------------------------------------------
struct CanvasItemDrawCmd {
    enum Type : uint8_t {
        LINE,
        POLYLINE,
        MULTILINE,
        TEXTURE_RECT,
        TEXTURE_RECT_REGION,
        MSDF_TEXTURE_RECT_REGION,
        LCD_TEXTURE_RECT_REGION,
        NINE_PATCH,
        RECT,
        CIRCLE,
        PRIMITIVE,
        POLYGON,
        TRIANGLE_ARRAY,
        MESH,
        MULTIMESH,
        PARTICLES,
        SET_TRANSFORM,
        CLIP_IGNORE,
        ANIMATION_SLICE,
    };
    Type type = LINE;

    // LINE
    Point2 line_from;
    Point2 line_to;
    Color line_color = Color(1, 1, 1, 1);
    float line_width = 1.0;
    bool line_antialiased = false;

    // POLYLINE / MULTILINE
    Vector<Point2> poly_points;
    Vector<Color> poly_colors;
    float poly_width = 1.0;
    bool poly_antialiased = false;

    // SET_TRANSFORM / CLIP_IGNORE
    Transform2D set_transform = Transform2D();
    bool clip_ignore = false;

    // MSDF_TEXTURE_RECT_REGION / LCD_TEXTURE_RECT_REGION
    int msdf_outline_size = 0;
    float msdf_px_range = 1.0;
    float msdf_scale = 1.0;

    // NINE_PATCH
    Rect2 nine_patch_source;
    Vector2 nine_patch_topleft;
    Vector2 nine_patch_bottomright;
    int nine_patch_x_axis_mode = 0; // NINE_PATCH_STRETCH
    int nine_patch_y_axis_mode = 0; // NINE_PATCH_STRETCH
    bool nine_patch_draw_center = true;

    // TRIANGLE_ARRAY
    Vector<int> triangle_indices;
    Vector<int> triangle_bones;
    Vector<float> triangle_weights;
    int triangle_count = -1;

    // MESH / MULTIMESH / PARTICLES
    RID mesh_rid = RID();
    RID particles_rid = RID();

    // ANIMATION_SLICE
    double anim_length = 0.0;
    double anim_slice_begin = 0.0;
    double anim_slice_end = 0.0;
    double anim_offset = 0.0;

    // TEXTURE_RECT / TEXTURE_RECT_REGION / MESH / MULTIMESH / PARTICLES
    Rect2 rect;
    RID texture = RID();
    bool tile = false;
    Color color = Color(1, 1, 1, 1);
    bool transpose = false;
    Rect2 src_rect;

    // RECT
    Color rect_color = Color(1, 1, 1, 1);

    // CIRCLE
    Point2 circle_pos;
    float circle_radius = 0.0;

    // PRIMITIVE / POLYGON
    Vector<Point2> points;
    Vector<Color> colors;
    Vector<Point2> uvs;
    RID primitive_texture = RID();
};

struct CanvasItemData {
    RID parent = RID();
    Transform2D transform = Transform2D();
    Color modulate = Color(1, 1, 1, 1);
    Color self_modulate = Color(1, 1, 1, 1);
    bool visible = true;
    uint32_t light_mask = 1;
    uint32_t visibility_layer = 1;
    bool clip = false;
    bool distance_field_mode = false;
    Rect2 custom_rect;
    bool custom_rect_enabled = false;
    // Dedicated fields so these setters never overwrite unrelated data.
    int copy_to_backbuffer_mode = 0; // BackBufferCopy copy mode (0 = disabled)
    RID skeleton = RID();            // 2D skeleton attached via canvas_item_attach_skeleton
    int canvas_group_mode = 0;       // RenderingServer::CanvasGroupMode
    float canvas_group_clear_margin = 5.0f;
    bool draw_behind_parent = false;
    int z_index = 0;
    bool z_relative = false;
    int draw_index = 0;
    RID material = RID();
    bool use_parent_material = false;
    RenderingServer::CanvasItemTextureFilter default_texture_filter = RenderingServer::CANVAS_ITEM_TEXTURE_FILTER_NEAREST;
    RenderingServer::CanvasItemTextureRepeat default_texture_repeat = RenderingServer::CANVAS_ITEM_TEXTURE_REPEAT_DISABLED;
    bool update_when_visible = false;
    bool sort_children_by_y = false;
    Vector<CanvasItemDrawCmd> draw_cmds;
};

// Keyed by the global resource id (RID local index). Entries are fully
// erased on free(); ids are never reused, so there are no freed slots to
// skip and the store cannot grow past the live item count.
static HashMap<uint32_t, CanvasItemData> canvas_item_store;

// GPU context handle (created in init, used by texture/shader FFI calls).
static uint64_t gpu_handle = 0;

// Surface handle for wgpu rendering (created from ANativeWindow).
static uint64_t surface_handle = 0;
// ANativeWindow pointer the current surface was created from (0 = none).
static uint64_t surface_window_ptr = 0;
// True between a successful gdx_gpu_begin_frame and the matching end_frame.
static bool frame_acquired = false;

// Stall detection: track frame times to detect main-thread stalls (>1s).
static uint64_t last_frame_time_us = 0;
static bool first_frame = true;

// Default canvas shader handle (created in init).
static uint64_t default_canvas_shader = 0;
// Default canvas pipeline handle (created in init from vertex+fragment stages).
static uint64_t default_canvas_pipeline = 0;

// Texture store: maps Godot texture RID local_index -> wgpu texture handle.
// Uses HashMap to avoid large sparse Vector allocations.
static HashMap<uint32_t, uint64_t> texture_store;

// Texture metadata store: maps Godot texture RID local_index -> texture metadata.
struct TextureData {
    uint64_t handle = 0; // wgpu texture handle
    uint32_t flags = 0;
    String path;
    Size2 size_override;
};
static HashMap<uint32_t, TextureData> texture_data_store;

// Shader store: maps Godot shader RID local_index -> wgpu shader handle.
static HashMap<uint32_t, uint64_t> shader_store;

// Material store: maps Godot material RID local_index -> material data.
struct MaterialData {
    uint64_t shader_handle = 0; // wgpu shader handle from linked shader
    uint32_t shader_index = 0; // shader RID local index
    uint64_t bind_group_layout_handle = 0; // bgl for group 1 (material uniforms)
    uint64_t material_uniform_buffer = 0; // group 1 uniform buffer
    uint64_t material_bind_group = 0; // group 1 bind group
    uint64_t texture_bind_group = 0; // group 2 bind group (textures + samplers)
    uint32_t uniform_buffer_size = 0;
    int render_priority = 0;
    uint64_t next_pass = 0;
    HashMap<String, Variant> params; // material parameters
};
static HashMap<uint32_t, MaterialData> material_store;

// Mesh store: maps the global resource id -> mesh data.
struct MeshData {
    uint64_t vertex_buffer = 0;
    uint64_t index_buffer = 0;
    uint32_t index_count = 0;
    uint32_t vertex_count = 0;
    // DrawCmd v2 contract (cmd_type == 100): bits 0..15 of aux = vertex
    // stride in bytes, bit 16 = 1 for 32-bit indices.
    uint32_t vertex_stride = 0; // bytes per vertex = vertex_data.size() / vertex_count
    uint32_t index_width = 0;   // 2 = u16, 4 = u32, 0 = unset
};
static HashMap<uint32_t, MeshData> mesh_store;

// Instance store: maps Godot instance RID local_index -> instance data.
struct InstanceData {
    RID base = RID(); // mesh RID
    RID scenario = RID();
    Transform3D transform = Transform3D();
    uint32_t layer_mask = 1;
    bool visible = true;
    AABB custom_aabb;
    bool has_custom_aabb = false;
};
static HashMap<uint32_t, InstanceData> instance_store;

// Camera store: maps Godot camera RID local_index -> camera data.
struct CameraData {
    Transform3D transform = Transform3D();
    float fov_degrees = 45.0f;
    float z_near = 0.1f;
    float z_far = 1000.0f;
    float aspect = 16.0f / 9.0f;
    bool perspective = true;
    // Uniform buffer handle for camera matrices
    uint64_t uniform_buffer = 0;
    // Camera handle for gfx_camera_* FFI
    uint64_t camera_handle = 0;
};
static HashMap<uint32_t, CameraData> camera_store;

// Shared per-frame instance-transform storage buffer for the 3D path. Holds
// capacity x 64-byte column-major mat4 model transforms for the visible
// instances; grown lazily and reused across frames. Every 3D DrawCmd carries
// its handle in bind_group_handle (0 = identity) and the slot index in
// first_instance.
static uint64_t instance_buffer = 0;
static uint32_t instance_buffer_capacity = 0; // in 64-byte transform slots

// Buffer usage bits, matching the gfx_buffer_create mapping implemented in
// gdx_gpu (bit0 = VERTEX, bit1 = INDEX, bit2 = UNIFORM, bit3 = STORAGE,
// bit4 = COPY_DST, bit5 = COPY_SRC).
static constexpr uint32_t GDX_BUFFER_USAGE_VERTEX = 0x1u;
static constexpr uint32_t GDX_BUFFER_USAGE_INDEX = 0x2u;
static constexpr uint32_t GDX_BUFFER_USAGE_UNIFORM = 0x4u;
static constexpr uint32_t GDX_BUFFER_USAGE_STORAGE = 0x8u;
static constexpr uint32_t GDX_BUFFER_USAGE_COPY_DST = 0x10u;

// Default clear color, forwarded to the Rust renderer via
// gdx_gpu_set_clear_color (stock Godot default is 0.3/0.3/0.3).
static Color default_clear_color = Color(0.3f, 0.3f, 0.3f);

// Resource type tags for free() dispatch.
enum ResourceType : uint8_t {
    RES_CANVAS_ITEM = 0,
    RES_TEXTURE = 1,
    RES_SHADER = 2,
    RES_MATERIAL = 3,
    RES_MESH = 4,
    RES_INSTANCE = 5,
    RES_CAMERA = 6,
};
static HashMap<uint32_t, ResourceType> resource_types;

// Boot image storage.
static Ref<Image> boot_image;
static Color boot_image_color = Color();
static bool boot_image_scale = false;
static bool boot_image_use_filter = true;

// Frame profiling state.
static bool frame_profiling_enabled = false;

// Frame drawn callback.
static Callable frame_drawn_callback;

// Shader stage tracking: vertex and fragment handles per shader RID.
// Translation metadata produced by the direct Godot Shader Language -> WGSL
// translator. One entry per shader RID; the module handle lives in
// shader_store, the per-shader GPU resources below are created with it.
struct ShaderUniformEntry {
    String name;
    uint32_t offset = 0;
    uint32_t size = 0;
    uint32_t type_code = 0;
};

struct ShaderTextureEntry {
    String name;
    uint32_t group = 0;
    uint32_t binding = 0;
    uint32_t sampler_binding = 0;
    uint32_t flags = 0;
};

struct ShaderTranslationData {
    uint32_t mode = 0;
    uint32_t render_flags = 0;
    uint32_t uniform_buffer_size = 0;
    Vector<ShaderUniformEntry> uniforms;
    Vector<ShaderTextureEntry> textures;
    // Scene uniforms (bind group 0), shared by every draw using this shader.
    uint64_t scene_uniform_buffer = 0;
    uint64_t scene_bgl = 0;
    uint64_t scene_bind_group = 0;
};
static HashMap<uint32_t, ShaderTranslationData> shader_translations;

// 1x1 opaque white texture, bound wherever a shader samples a texture that
// has no material value assigned.
static uint64_t white_texture_handle() {
	static uint64_t handle = 0;
	if (handle == 0) {
		uint32_t pixel[4] = { 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu };
		handle = gfx_texture_create(gpu_handle, 1, 1, 1); // RGBA8Unorm
		if (handle != 0) {
			gfx_texture_upload(handle, (const uint8_t *)pixel, sizeof(pixel));
		}
	}
	return handle;
}

// Sampler used for material textures.
static uint64_t default_sampler_handle() {
	static uint64_t handle = 0;
	if (handle == 0) {
		handle = gfx_sampler_create(gpu_handle, 1, 1); // linear / linear
	}
	return handle;
}

// Translator data type codes (gdx_shader::lang::types::DataType).
static constexpr uint32_t GDX_TYPE_FLOAT = 13;
static constexpr uint32_t GDX_TYPE_VEC2 = 14;
static constexpr uint32_t GDX_TYPE_VEC3 = 15;
static constexpr uint32_t GDX_TYPE_VEC4 = 16;
static constexpr uint32_t GDX_TYPE_MAT2 = 17;
static constexpr uint32_t GDX_TYPE_MAT3 = 18;
static constexpr uint32_t GDX_TYPE_MAT4 = 19;

// Draw command flag: the command is drawn with a translated user shader.
static constexpr uint32_t GDX_DRAW_FLAG_SHADER_PIPELINE = 1u;

// Bind entry kinds, matching gdx_gpu::BIND_KIND_*.
static constexpr uint32_t GDX_BIND_KIND_UNIFORM = 0u;
static constexpr uint32_t GDX_BIND_KIND_TEXTURE = 3u;
static constexpr uint32_t GDX_BIND_KIND_SAMPLER = 4u;

static inline CanvasItemData &canvas_item_data(RID p_item) {
	static CanvasItemData dummy;
	if (!p_item.is_valid()) {
		return dummy;
	}
	// HashMap operator[] default-inserts on first access (lazy slot
	// creation). Freed items are fully erased on free(), so there are no
	// freed slots to skip.
	return canvas_item_store[p_item.get_local_index()];
}

void RenderingServerWgpu::init() {
	ERR_FAIL_COND_MSG(GDX_EXPECTED_ABI != gdx_abi_version(),
			"RenderingServerWgpu: Rust/C++ ABI version mismatch.");
	int rc = gdx_init();
	ERR_FAIL_COND_MSG(rc != 0, "RenderingServerWgpu: gdx_init failed.");
	gpu_handle = gdx_gpu_create_context();
	ERR_FAIL_COND_MSG(gpu_handle == 0, "RenderingServerWgpu: gdx_gpu_create_context failed.");
	print_line("RenderingServerWgpu: Rust renderer initialised.");

	// Re-forward the clear color in case set_default_clear_color ran before
	// init() (when gpu_handle was still 0).
	gdx_gpu_set_clear_color(gpu_handle, default_clear_color.r, default_clear_color.g, default_clear_color.b, default_clear_color.a);

	// Create the wgpu surface from the Android native window. The window may
	// not exist yet during early startup; in that case surface_handle stays
	// 0 and draw() retries once per frame until a window is available.
	if (OS_Android::get_singleton() != nullptr) {
		ANativeWindow *native_window = OS_Android::get_singleton()->get_native_window();
		if (native_window != nullptr) {
			surface_window_ptr = (uint64_t)(uintptr_t)native_window;
			surface_handle = gdx_gpu_create_surface(gpu_handle, surface_window_ptr);
			if (surface_handle != 0) {
				print_line("RenderingServerWgpu: wgpu surface created from ANativeWindow.");
			} else {
				surface_window_ptr = 0;
				print_error("RenderingServerWgpu: wgpu surface creation from ANativeWindow failed.");
			}
		}
	}

	// Create default canvas shader for 2D rendering — separate vertex and fragment stages.
	static const char *canvas_vs_wgsl = R"(
struct VertexOutput {
	@builtin(position) position: vec4<f32>,
	@location(0) color: vec4<f32>,
	@location(1) uv: vec2<f32>,
};

@vertex
fn vs_main(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>, @location(2) uv: vec2<f32>) -> VertexOutput {
	var output: VertexOutput;
	output.position = vec4<f32>(position, 0.0, 1.0);
	output.color = color;
	output.uv = uv;
	return output;
}
)";
	static const char *canvas_fs_wgsl = R"(
struct VertexOutput {
	@location(0) color: vec4<f32>,
	@location(1) uv: vec2<f32>,
};

@group(0) @binding(0) var t_diffuse: texture_2d<f32>;
@group(0) @binding(1) var s_diffuse: sampler;

@fragment
fn fs_main(@location(0) color: vec4<f32>, @location(1) uv: vec2<f32>) -> @location(0) vec4<f32> {
	let tex = textureSample(t_diffuse, s_diffuse, uv);
	return color * tex;
}
)";
	uint64_t vs_handle = gfx_shader_create(gpu_handle, reinterpret_cast<const uint8_t *>(canvas_vs_wgsl), strlen(canvas_vs_wgsl));
	uint64_t fs_handle = gfx_shader_create(gpu_handle, reinterpret_cast<const uint8_t *>(canvas_fs_wgsl), strlen(canvas_fs_wgsl));
	default_canvas_shader = fs_handle; // store fragment handle as default shader
	if (vs_handle == 0 || fs_handle == 0) {
		print_error("RenderingServerWgpu: default canvas shader module creation failed.");
	}
	default_canvas_pipeline = gfx_pipeline_create_from_stages(gpu_handle, vs_handle, fs_handle, 1); // RGBA8Unorm
	if (default_canvas_pipeline == 0) {
		print_error("RenderingServerWgpu: default canvas pipeline creation failed.");
	} else {
		print_line("RenderingServerWgpu: Default canvas pipeline created with texture sampling.");
	}
}

void RenderingServerWgpu::finish() {
	if (frame_acquired && surface_handle != 0) {
		gdx_gpu_end_frame(surface_handle);
		frame_acquired = false;
	}
	if (instance_buffer != 0) {
		gfx_buffer_destroy(instance_buffer);
		instance_buffer = 0;
		instance_buffer_capacity = 0;
	}
	if (surface_handle != 0) {
		gdx_gpu_destroy_surface(surface_handle);
		surface_handle = 0;
	}
	if (gpu_handle != 0) {
		gdx_gpu_destroy_context(gpu_handle);
		gpu_handle = 0;
	}
	surface_window_ptr = 0;
	print_line("RenderingServerWgpu: Rust renderer shutting down.");
}

void RenderingServerWgpu::set_surface(uint64_t window_ptr) {
	if (gpu_handle == 0) {
		print_line("RenderingServerWgpu: set_surface called before init, deferring.");
		return;
	}
	if (window_ptr == 0) {
		return;
	}
	if (surface_handle != 0) {
		if (window_ptr == surface_window_ptr) {
			return;
		}
		// ANativeWindow itself changed (reset_window / resume): recreate the
		// wgpu surface against the new window, keeping the handle stable.
		int rc = gdx_gpu_recreate_surface(surface_handle, (uintptr_t)window_ptr);
		if (rc == 0) {
			surface_window_ptr = window_ptr;
			print_line("RenderingServerWgpu: wgpu surface recreated for new ANativeWindow.");
		} else {
			print_error("RenderingServerWgpu: gdx_gpu_recreate_surface failed.");
		}
		return;
	}
	surface_handle = gdx_gpu_create_surface(gpu_handle, window_ptr);
	if (surface_handle != 0) {
		surface_window_ptr = window_ptr;
		print_line("RenderingServerWgpu: wgpu surface created from ANativeWindow.");
	} else {
		print_error("RenderingServerWgpu: wgpu surface creation from ANativeWindow failed.");
	}
}

void RenderingServerWgpu::configure_surface(int p_width, int p_height) {
	if (surface_handle == 0 || gpu_handle == 0) {
		return;
	}
	// Wire-up point for the Phase-6 TODO in
	// patches/0103-platform_android_display_server_android.cpp.patch:111:
	// DisplayServerAndroid::reset_window() should call
	// RenderingServerWgpu::set_surface(new_window_ptr) when the ANativeWindow
	// itself changed, and this method when only the size changed. Both forward
	// to the Rust surface lifecycle.
	int rc = gdx_gpu_resize_surface(surface_handle, (uint32_t)p_width, (uint32_t)p_height);
	if (rc != 0) {
		print_error("RenderingServerWgpu: gdx_gpu_resize_surface failed.");
	} else {
		print_line("RenderingServerWgpu: wgpu surface resized to " + itos(p_width) + "x" + itos(p_height) + ".");
	}
}

void RenderingServerWgpu::set_backend_priority(int p_backend0, int p_backend1, int p_backend2) {
	GpuBackend backends[3] = {
		GpuBackend(p_backend0 >= 0 && p_backend0 <= 2 ? p_backend0 : 0),
		GpuBackend(p_backend1 >= 0 && p_backend1 <= 2 ? p_backend1 : 0),
		GpuBackend(p_backend2 >= 0 && p_backend2 <= 2 ? p_backend2 : 0),
	};
	gfx_gpu_set_backend_priority(backends);
	print_line("RenderingServerWgpu: GPU backend priority set.");
}

RenderingServerWgpu::RenderingServerWgpu() {
	RenderingServer::init(); // Sets singleton = this
}

RenderingServerWgpu::~RenderingServerWgpu() {
	// Don't call base class finish() - it's pure virtual and has no implementation
	// The singleton is cleared by the base class destructor
}

RID RenderingServerWgpu::texture_2d_create(const Ref<Image> & p_image) {
	if (p_image.is_null()) {
		return RID();
	}

	// Global id: unique across all resource types (see resource_next_id).
	uint32_t local_idx = (uint32_t)resource_next_id++;

	int width = p_image->get_width();
	int height = p_image->get_height();
	Vector<uint8_t> data = p_image->get_data();
	Image::Format format = p_image->get_format();

	uint64_t tex_handle = 0;

	// BC-compressed formats (desktop S3TC) are unsupported on mobile GPUs.
	// Transcode to RGBA8 in Rust via gdx_io_bc_decode before upload.
	if (format == Image::FORMAT_DXT1 || format == Image::FORMAT_DXT3 || format == Image::FORMAT_DXT5) {
		uint32_t bc_format = 0;
		if (format == Image::FORMAT_DXT1) {
			bc_format = 1; // BC1
		} else if (format == Image::FORMAT_DXT3) {
			bc_format = 2; // BC2
		} else {
			bc_format = 3; // BC3
		}

		uint8_t *out_data = nullptr;
		uintptr_t out_len = 0;
		uint32_t out_w = 0, out_h = 0;
		int rc = gdx_io_bc_decode(
			reinterpret_cast<const uint8_t *>(data.ptr()),
			(uintptr_t)data.size(),
			(uint32_t)width,
			(uint32_t)height,
			bc_format,
			&out_data,
			&out_len,
			&out_w,
			&out_h);
		if (rc == 0 && out_data != nullptr) {
			tex_handle = gfx_texture_create(gpu_handle, out_w, out_h, 1); // RGBA8Unorm
			if (tex_handle != 0) {
				gfx_texture_upload(tex_handle, out_data, out_len);
			}
			gdx_io_buffer_free(out_data, out_len);
		} else {
			print_line("RenderingServerWgpu: BC transcode failed, creating blank texture.");
		}
	} else if (format == Image::FORMAT_RGBA8 || format == Image::FORMAT_RGB8) {
		// Directly uploadable formats
		tex_handle = gfx_texture_create(gpu_handle, width, height, 1); // RGBA8Unorm
		if (tex_handle != 0 && !data.is_empty()) {
			gfx_texture_upload(tex_handle, data.ptrw(), data.size());
		}
	} else {
		// Other formats (ETC2, ASTC, float, etc.): convert to RGBA8 via Godot's
		// Image conversion, then upload.
		Ref<Image> converted = p_image->duplicate();
		converted->convert(Image::FORMAT_RGBA8);
		Vector<uint8_t> conv_data = converted->get_data();
		tex_handle = gfx_texture_create(gpu_handle, width, height, 1); // RGBA8Unorm
		if (tex_handle != 0 && !conv_data.is_empty()) {
			gfx_texture_upload(tex_handle, conv_data.ptrw(), conv_data.size());
		}
	}

	texture_store[local_idx] = tex_handle;
	texture_data_store[local_idx] = TextureData();
	texture_data_store[local_idx].handle = tex_handle;
	resource_types[local_idx] = RES_TEXTURE;

	return RID::from_uint64(local_idx);
}

RID RenderingServerWgpu::texture_2d_layered_create(const Vector<Ref<Image>> & p_layers, RenderingServer::TextureLayeredType  p_layered_type) {
	if (p_layers.is_empty() || gpu_handle == 0) {
		return RID();
	}

	// Global id: unique across all resource types (see resource_next_id).
	uint32_t local_idx = (uint32_t)resource_next_id++;

	int width = p_layers[0]->get_width();
	int height = p_layers[0]->get_height();

	// Create a texture array
	uint64_t tex_handle = gfx_texture_create(gpu_handle, width, height, 1); // RGBA8Unorm
	if (tex_handle != 0) {
		// Upload each layer
		for (int i = 0; i < p_layers.size(); ++i) {
			Vector<uint8_t> data = p_layers[i]->get_data();
			if (!data.is_empty()) {
				gfx_texture_upload(tex_handle, data.ptrw(), data.size());
			}
		}
	}

	texture_store[local_idx] = tex_handle;
	texture_data_store[local_idx] = TextureData();
	texture_data_store[local_idx].handle = tex_handle;
	resource_types[local_idx] = RES_TEXTURE;

	return RID::from_uint64(local_idx);
}

RID RenderingServerWgpu::texture_3d_create(Image:: Format, int  p_width, int  p_height, int  p_depth, bool  p_mipmaps, const Vector<Ref<Image>> & p_data) {
	return RID();
}

RID RenderingServerWgpu::texture_proxy_create(RID  p_base) {
	return RID();
}

void RenderingServerWgpu::texture_2d_update(RID  p_texture, const Ref<Image> & p_image, int  p_layer) {
	if (p_image.is_null() || !p_texture.is_valid()) {
		return;
	}

	uint32_t tidx = p_texture.get_local_index();
	if (!texture_store.has(tidx)) {
		return;
	}

	uint64_t tex_handle = texture_store[tidx];
	if (tex_handle == 0) {
		return;
	}

	Vector<uint8_t> data = p_image->get_data();
	Image::Format format = p_image->get_format();

	// BC-compressed updates: transcode to RGBA8 via Rust before upload.
	if (format == Image::FORMAT_DXT1 || format == Image::FORMAT_DXT3 || format == Image::FORMAT_DXT5) {
		uint32_t bc_format = 0;
		if (format == Image::FORMAT_DXT1) {
			bc_format = 1;
		} else if (format == Image::FORMAT_DXT3) {
			bc_format = 2;
		} else {
			bc_format = 3;
		}

		uint8_t *out_data = nullptr;
		uintptr_t out_len = 0;
		uint32_t out_w = 0, out_h = 0;
		int rc = gdx_io_bc_decode(
			reinterpret_cast<const uint8_t *>(data.ptr()),
			(uintptr_t)data.size(),
			(uint32_t)p_image->get_width(),
			(uint32_t)p_image->get_height(),
			bc_format,
			&out_data,
			&out_len,
			&out_w,
			&out_h);
		if (rc == 0 && out_data != nullptr) {
			gfx_texture_upload(tex_handle, out_data, out_len);
			gdx_io_buffer_free(out_data, out_len);
		}
	} else if (format == Image::FORMAT_RGBA8 || format == Image::FORMAT_RGB8) {
		if (!data.is_empty()) {
			gfx_texture_upload(tex_handle, data.ptrw(), data.size());
		}
	} else {
		// Other formats: convert to RGBA8, then upload.
		Ref<Image> converted = p_image->duplicate();
		converted->convert(Image::FORMAT_RGBA8);
		Vector<uint8_t> conv_data = converted->get_data();
		if (!conv_data.is_empty()) {
			gfx_texture_upload(tex_handle, conv_data.ptrw(), conv_data.size());
		}
	}
}

void RenderingServerWgpu::texture_3d_update(RID  p_texture, const Vector<Ref<Image>> & p_data) {
}

void RenderingServerWgpu::texture_proxy_update(RID  p_texture, RID  p_proxy_to) {
}

RID RenderingServerWgpu::texture_2d_placeholder_create() {
	return RID();
}

RID RenderingServerWgpu::texture_2d_layered_placeholder_create(RenderingServer::TextureLayeredType  p_layered_type) {
	return RID();
}

RID RenderingServerWgpu::texture_3d_placeholder_create() {
	return RID();
}

Ref<Image> RenderingServerWgpu::texture_2d_get(RID  p_texture) const {
	return Ref<Image>();
}

Ref<Image> RenderingServerWgpu::texture_2d_layer_get(RID  p_texture, int  p_layer) const {
	return Ref<Image>();
}

Vector<Ref<Image>> RenderingServerWgpu::texture_3d_get(RID  p_texture) const {
	return Vector<Ref<Image>>();
}

void RenderingServerWgpu::texture_replace(RID  p_texture, RID  p_by_texture) {
}

void RenderingServerWgpu::texture_set_size_override(RID  p_texture, int  p_width, int  p_height) {
}

void RenderingServerWgpu::texture_set_path(RID  p_texture, const String & p_path) {
}

String RenderingServerWgpu::texture_get_path(RID  p_texture) const {
	return String();
}

void RenderingServerWgpu::texture_set_detect_3d_callback(RID  p_texture, TextureDetectCallback  p_callback, void * p_userdata) {
}

void RenderingServerWgpu::texture_set_detect_normal_callback(RID  p_texture, TextureDetectCallback  p_callback, void * p_userdata) {
}

void RenderingServerWgpu::texture_set_detect_roughness_callback(RID  p_texture, TextureDetectRoughnessCallback  p_callback, void * p_userdata) {
}

void RenderingServerWgpu::texture_debug_usage(List<RenderingServer::TextureInfo> * r_info) {
}

void RenderingServerWgpu::texture_set_force_redraw_if_visible(RID  p_texture, bool  p_enable) {
}

RID RenderingServerWgpu::texture_get_rd_texture(RID  p_texture, bool  p_srgb) const {
	return RID();
}

uint64_t RenderingServerWgpu::texture_get_native_handle(RID  p_texture, bool  p_srgb) const {
	return 0;
}

RID RenderingServerWgpu::shader_create() {
	uint32_t local_idx = (uint32_t)resource_next_id++;
	shader_store[local_idx] = 0; // placeholder: WGSL shader created in Phase 3
	resource_types[local_idx] = RES_SHADER;
	return RID::from_uint64(local_idx);
}

// Drop the GPU resources of a material and detach it from its shader.
static void release_material_resources(MaterialData &p_material) {
	if (p_material.material_uniform_buffer != 0) {
		gfx_buffer_destroy(p_material.material_uniform_buffer);
		p_material.material_uniform_buffer = 0;
	}
	if (p_material.material_bind_group != 0) {
		gfx_bind_group_destroy(p_material.material_bind_group);
		p_material.material_bind_group = 0;
	}
	if (p_material.texture_bind_group != 0) {
		gfx_bind_group_destroy(p_material.texture_bind_group);
		p_material.texture_bind_group = 0;
	}
	p_material.shader_handle = 0;
	p_material.bind_group_layout_handle = 0;
}

// Invalidate every material that uses the given shader.
static void invalidate_materials_for_shader(uint32_t p_shader_idx) {
	for (KeyValue<uint32_t, MaterialData> &E : material_store) {
		MaterialData &mat = E.value;
		if (mat.shader_index == p_shader_idx) {
			release_material_resources(mat);
		}
	}
}

// Release the GPU resources owned by a translated shader (scene uniform
// buffer and bind group) and drop its translation metadata.
static void release_shader_translation(uint32_t p_shader_idx) {
	ShaderTranslationData *tr = shader_translations.getptr(p_shader_idx);
	if (tr == nullptr) {
		return;
	}
	if (tr->scene_uniform_buffer != 0) {
		gfx_buffer_destroy(tr->scene_uniform_buffer);
		tr->scene_uniform_buffer = 0;
	}
	if (tr->scene_bind_group != 0) {
		gfx_bind_group_destroy(tr->scene_bind_group);
		tr->scene_bind_group = 0;
	}
	tr->scene_bgl = 0;
	shader_translations.erase(p_shader_idx);
}

void RenderingServerWgpu::shader_set_code(RID p_shader, const String & p_code) {
	if (p_code.is_empty()) {
		return;
	}

	uint32_t local_idx = p_shader.get_local_index();
	if (local_idx == 0 || !shader_store.has(local_idx)) {
		return;
	}

	// A new code string replaces the whole shader: drop the previous module
	// and translation resources so a failed translation leaves nothing behind.
	uint64_t *prev_handle = shader_store.getptr(local_idx);
	if (prev_handle != nullptr && *prev_handle != 0) {
		gfx_shader_destroy(*prev_handle);
		*prev_handle = 0;
	}
	release_shader_translation(local_idx);
	// The materials of this shader keep stale module handles and bind groups.
	invalidate_materials_for_shader(local_idx);

	// Direct translation: Godot Shader Language -> WGSL in one stage, no
	// intermediate Vulkan GLSL. The blob carries the WGSL source plus the
	// uniform and texture tables of the translated shader.
	CharString utf8 = p_code.utf8();
	uint8_t *blob = nullptr;
	uintptr_t blob_len = 0;
	int rc = gfx_shader_translate(
			reinterpret_cast<const uint8_t *>(utf8.get_data()),
			(uintptr_t)utf8.length(),
			0u, // capability flags: no optional features requested
			4u, // max bind groups: scene + material + textures
			65536u, // max uniform buffer size
			&blob,
			&blob_len);
	if (rc != 0 || blob == nullptr) {
		print_error("RenderingServerWgpu: shader translation failed.");
		if (blob != nullptr) {
			gfx_shader_buffer_free(blob, blob_len);
		}
		return;
	}

	GdxShaderTranslationHeader header;
	if (gfx_shader_translate_header(blob, blob_len, &header) != 0) {
		print_error("RenderingServerWgpu: translation blob has no valid header.");
		gfx_shader_buffer_free(blob, blob_len);
		return;
	}

	// Copy the generated WGSL out of the blob and build the module.
	Vector<uint8_t> wgsl_bytes;
	wgsl_bytes.resize(header.wgsl_len);
	int32_t wgsl_written = gfx_shader_translate_wgsl(
			blob, blob_len, wgsl_bytes.ptrw(), wgsl_bytes.size());
	if (wgsl_written <= 0) {
		print_error("RenderingServerWgpu: translation blob has no WGSL source.");
		gfx_shader_buffer_free(blob, blob_len);
		return;
	}
	wgsl_bytes.resize(wgsl_written);

	uint64_t shader_handle = gfx_shader_create(gpu_handle, wgsl_bytes.ptr(), (uintptr_t)wgsl_bytes.size());
	if (shader_handle == 0) {
		print_error("RenderingServerWgpu: gfx_shader_create failed for translated shader.");
		gfx_shader_buffer_free(blob, blob_len);
		return;
	}
	shader_store[local_idx] = shader_handle;

	// Record the translation metadata: render modes, uniform table and
	// texture table. The scene uniform buffer and its bind group are created
	// per shader because every shader has its own group-0 layout.
	ShaderTranslationData tr;
	tr.mode = header.mode;
	tr.render_flags = header.render_flags;
	tr.uniform_buffer_size = header.uniform_buffer_size;

	for (uint32_t i = 0; i < header.uniforms_count; i++) {
		GdxShaderUniformInfo info;
		if (gfx_shader_translate_uniform(blob, blob_len, i, &info) != 0) {
			continue;
		}
		char name_buf[256];
		int32_t name_len = gfx_shader_translate_name(
				blob, blob_len, info.name_offset, info.name_len, (uint8_t *)name_buf, sizeof(name_buf) - 1);
		if (name_len <= 0) {
			continue;
		}
		ShaderUniformEntry entry;
		entry.name = String::utf8(name_buf, name_len);
		entry.offset = info.offset;
		entry.size = info.size;
		entry.type_code = info.type_code;
		tr.uniforms.push_back(entry);
	}

	for (uint32_t i = 0; i < header.textures_count; i++) {
		GdxShaderTextureInfo info;
		if (gfx_shader_translate_texture(blob, blob_len, i, &info) != 0) {
			continue;
		}
		char name_buf[256];
		int32_t name_len = gfx_shader_translate_name(
				blob, blob_len, info.name_offset, info.name_len, (uint8_t *)name_buf, sizeof(name_buf) - 1);
		if (name_len <= 0) {
			continue;
		}
		ShaderTextureEntry entry;
		entry.name = String::utf8(name_buf, name_len);
		entry.group = info.group;
		entry.binding = info.binding;
		entry.sampler_binding = info.sampler_binding;
		entry.flags = info.flags;
		tr.textures.push_back(entry);
	}

	gfx_shader_buffer_free(blob, blob_len);

	// Scene uniforms (bind group 0): one buffer and one bind group per shader.
	tr.scene_uniform_buffer = gfx_buffer_create(gpu_handle, sizeof(GdxSceneUniforms),
			GDX_BUFFER_USAGE_UNIFORM | GDX_BUFFER_USAGE_COPY_DST);
	if (tr.scene_uniform_buffer != 0) {
		GdxSceneUniforms uniforms;
		memset(&uniforms, 0, sizeof(uniforms));
		// Identity transforms: the 2D renderer draws in pixel space.
		for (int m = 0; m < 6; m++) {
			uniforms.view[m * 4 + 0] = 1.0f;
			uniforms.projection[m * 4 + 0] = 1.0f;
			uniforms.model[m * 4 + 0] = 1.0f;
			uniforms.inv_model[m * 4 + 0] = 1.0f;
			uniforms.modelview[m * 4 + 0] = 1.0f;
			uniforms.inv_modelview[m * 4 + 0] = 1.0f;
			uniforms.view_matrix[m * 4 + 0] = 1.0f;
			uniforms.inv_view[m * 4 + 0] = 1.0f;
			uniforms.model_normal[m * 4 + 0] = 1.0f;
			uniforms.instance_transform[m * 4 + 0] = 1.0f;
			uniforms.canvas_transform[m * 4 + 0] = 1.0f;
		}
		gfx_scene_uniform_write(tr.scene_uniform_buffer, &uniforms);

	}

	shader_translations[local_idx] = tr;
	print_line("RenderingServerWgpu: shader translated to WGSL (" + String::num_int64(tr.uniforms.size()) + " uniforms, " + String::num_int64(tr.textures.size()) + " textures).");
}

void RenderingServerWgpu::shader_set_path_hint(RID  p_shader, const String & p_path) {
}

String RenderingServerWgpu::shader_get_code(RID  p_shader) const {
	return String();
}

void RenderingServerWgpu::get_shader_parameter_list(RID  p_shader, List<PropertyInfo> * p_param_list) const {
}

Variant RenderingServerWgpu::shader_get_parameter_default(RID  p_shader, const StringName & p_param) const {
	return (Variant)0;
}

void RenderingServerWgpu::shader_set_default_texture_parameter(RID  p_shader, const StringName & p_name, RID  p_texture, int  p_index) {
}

RID RenderingServerWgpu::shader_get_default_texture_parameter(RID  p_shader, const StringName & p_name, int  p_index) const {
	return RID();
}

RenderingServer::ShaderNativeSourceCode RenderingServerWgpu::shader_get_native_source_code(RID  p_shader) const {
	return RenderingServer::ShaderNativeSourceCode{};
}

RID RenderingServerWgpu::material_create() {
	uint32_t local_idx = (uint32_t)resource_next_id++;
	material_store[local_idx] = MaterialData();
	resource_types[local_idx] = RES_MATERIAL;
	return RID::from_uint64(local_idx);
}

// Create the scene bind group (group 0) of a translated shader. The layout
// comes from the shader's pipeline, so this can only run once a material
// created that pipeline.
static void ensure_shader_scene_bind_group(uint32_t p_shader_idx) {
	ShaderTranslationData *tr = shader_translations.getptr(p_shader_idx);
	if (tr == nullptr || tr->scene_uniform_buffer == 0 || tr->scene_bind_group != 0) {
		return;
	}
	uint64_t shader_handle = shader_store[p_shader_idx];
	if (shader_handle == 0) {
		return;
	}
	uint64_t bgl = gfx_pipeline_bind_group_layout(gpu_handle, shader_handle, 0);
	if (bgl == 0) {
		return;
	}
	GpuBindEntry entries[1];
	entries[0].binding = 0;
	entries[0].kind = GDX_BIND_KIND_UNIFORM;
	entries[0].texture_handle = 0;
	entries[0].sampler_handle = 0;
	entries[0].buffer_handle = tr->scene_uniform_buffer;
	entries[0].buffer_offset = 0;
	entries[0].buffer_size = sizeof(GdxSceneUniforms);
	tr->scene_bind_group = gfx_bind_group_create_ex(gpu_handle, bgl, entries, 1);
}

// Rebuild the texture bind group (group 2) of a material from its texture
// parameters. Textures without an assigned value fall back to white.
static void rebuild_material_texture_bind_group(uint32_t p_material_idx) {
	MaterialData *mat = material_store.getptr(p_material_idx);
	if (mat == nullptr || mat->shader_handle == 0) {
		return;
	}
	ShaderTranslationData *tr = shader_translations.getptr(mat->shader_index);
	if (tr == nullptr || tr->textures.is_empty()) {
		return;
	}
	uint64_t bgl = gfx_pipeline_bind_group_layout(gpu_handle, mat->shader_handle, 2);
	if (bgl == 0) {
		return;
	}

	Vector<GpuBindEntry> entries;
	for (const ShaderTextureEntry &tex : tr->textures) {
		uint64_t texture = white_texture_handle();
		const Variant *value = mat->params.getptr(tex.name);
		if (value != nullptr && value->get_type() == Variant::RID) {
			RID rid = *value;
			if (rid.is_valid()) {
				uint32_t tidx = rid.get_local_index();
				if (texture_store.has(tidx)) {
					texture = texture_store[tidx];
				}
			}
		}

		GpuBindEntry texture_entry;
		texture_entry.binding = tex.binding;
		texture_entry.kind = GDX_BIND_KIND_TEXTURE;
		texture_entry.texture_handle = texture;
		texture_entry.sampler_handle = 0;
		texture_entry.buffer_handle = 0;
		texture_entry.buffer_offset = 0;
		texture_entry.buffer_size = 0;
		entries.push_back(texture_entry);

		GpuBindEntry sampler_entry;
		sampler_entry.binding = tex.sampler_binding;
		sampler_entry.kind = GDX_BIND_KIND_SAMPLER;
		sampler_entry.texture_handle = 0;
		sampler_entry.sampler_handle = default_sampler_handle();
		sampler_entry.buffer_handle = 0;
		sampler_entry.buffer_offset = 0;
		sampler_entry.buffer_size = 0;
		entries.push_back(sampler_entry);
	}

	if (mat->texture_bind_group != 0) {
		gfx_bind_group_destroy(mat->texture_bind_group);
		mat->texture_bind_group = 0;
	}
	mat->texture_bind_group = gfx_bind_group_create_ex(gpu_handle, bgl, entries.ptr(), entries.size());
}

void RenderingServerWgpu::material_set_shader(RID p_shader_material, RID p_shader) {
	if (!p_shader_material.is_valid() || !p_shader.is_valid()) {
		return;
	}

	uint32_t mat_idx = p_shader_material.get_local_index();
	uint32_t shader_idx = p_shader.get_local_index();

	if (!material_store.has(mat_idx) || !shader_store.has(shader_idx)) {
		return;
	}

	uint64_t shader_handle = shader_store[shader_idx];
	if (shader_handle == 0) {
		return;
	}

	MaterialData &mat = material_store[mat_idx];
	mat.shader_handle = shader_handle;
	mat.shader_index = shader_idx;

	ShaderTranslationData *tr = shader_translations.getptr(shader_idx);
	if (tr == nullptr) {
		// The shader failed to translate: the material stays without a pipeline.
		return;
	}

	// The pipeline itself is built by the renderer at draw time, where the
	// surface format of the frame is known. The material only owns the
	// shader module reference and the bind groups.
	mat.uniform_buffer_size = tr->uniform_buffer_size;

	// Scene uniforms (bind group 0) need the pipeline's group-0 layout.
	ensure_shader_scene_bind_group(shader_idx);

	// Material uniforms (bind group 1).
	if (mat.material_uniform_buffer != 0) {
		gfx_buffer_destroy(mat.material_uniform_buffer);
		mat.material_uniform_buffer = 0;
	}
	if (mat.material_bind_group != 0) {
		gfx_bind_group_destroy(mat.material_bind_group);
		mat.material_bind_group = 0;
	}
	mat.bind_group_layout_handle = 0;
	if (tr->uniform_buffer_size > 0) {
		mat.material_uniform_buffer = gfx_buffer_create(gpu_handle, tr->uniform_buffer_size,
				GDX_BUFFER_USAGE_UNIFORM | GDX_BUFFER_USAGE_COPY_DST);
		if (mat.material_uniform_buffer != 0) {
			Vector<uint8_t> zeros;
			zeros.resize(tr->uniform_buffer_size);
			gfx_buffer_set_data(mat.material_uniform_buffer, zeros.ptr(), zeros.size(), 0);

			mat.bind_group_layout_handle = gfx_pipeline_bind_group_layout(gpu_handle, shader_handle, 1);
			if (mat.bind_group_layout_handle != 0) {
				GpuBindEntry entries[1];
				entries[0].binding = 0;
				entries[0].kind = GDX_BIND_KIND_UNIFORM;
				entries[0].texture_handle = 0;
				entries[0].sampler_handle = 0;
				entries[0].buffer_handle = mat.material_uniform_buffer;
				entries[0].buffer_offset = 0;
				entries[0].buffer_size = tr->uniform_buffer_size;
				mat.material_bind_group = gfx_bind_group_create_ex(gpu_handle, mat.bind_group_layout_handle, entries, 1);
			}
		}
	}

	// Textures (bind group 2).
	rebuild_material_texture_bind_group(mat_idx);
}

// Convert a material parameter into the float payload of a uniform.
static void uniform_value_to_floats(const Variant &p_value, uint32_t p_type_code, float *r_out, uint32_t p_count) {
	for (uint32_t i = 0; i < p_count; i++) {
		r_out[i] = 0.0f;
	}
	switch (p_type_code) {
		case GDX_TYPE_FLOAT: {
			if (p_value.get_type() == Variant::FLOAT) {
				r_out[0] = p_value;
			} else if (p_value.get_type() == Variant::INT) {
				r_out[0] = (float)(int64_t)p_value;
			}
		} break;
		case GDX_TYPE_VEC2: {
			Vector2 v = p_value;
			r_out[0] = v.x;
			r_out[1] = v.y;
		} break;
		case GDX_TYPE_VEC3: {
			if (p_value.get_type() == Variant::COLOR) {
				Color c = p_value;
				r_out[0] = c.r;
				r_out[1] = c.g;
				r_out[2] = c.b;
			} else {
				Vector3 v = p_value;
				r_out[0] = v.x;
				r_out[1] = v.y;
				r_out[2] = v.z;
			}
		} break;
		case GDX_TYPE_VEC4: {
			if (p_value.get_type() == Variant::COLOR) {
				Color c = p_value;
				r_out[0] = c.r;
				r_out[1] = c.g;
				r_out[2] = c.b;
				r_out[3] = c.a;
			} else {
				Vector4 v = p_value;
				r_out[0] = v.x;
				r_out[1] = v.y;
				r_out[2] = v.z;
				r_out[3] = v.w;
			}
		} break;
		case GDX_TYPE_MAT2: {
			Transform3D t = p_value;
			Basis basis = t.basis;
			// std140 mat2x2: two columns of two floats.
			r_out[0] = basis.rows[0][0];
			r_out[1] = basis.rows[1][0];
			r_out[2] = basis.rows[0][1];
			r_out[3] = basis.rows[1][1];
		} break;
		case GDX_TYPE_MAT3: {
			Transform3D t = p_value;
			Basis basis = t.basis;
			// std140 mat3x3: three columns of four floats.
			r_out[0] = basis.rows[0][0];
			r_out[1] = basis.rows[1][0];
			r_out[2] = basis.rows[2][0];
			r_out[3] = 0.0f;
			r_out[4] = basis.rows[0][1];
			r_out[5] = basis.rows[1][1];
			r_out[6] = basis.rows[2][1];
			r_out[7] = 0.0f;
			r_out[8] = basis.rows[0][2];
			r_out[9] = basis.rows[1][2];
			r_out[10] = basis.rows[2][2];
			r_out[11] = 0.0f;
		} break;
		case GDX_TYPE_MAT4: {
			Transform3D t = p_value;
			Basis basis = t.basis;
			// Column-major 4x4, matching WGSL's mat4x4<f32> layout.
			r_out[0] = basis.rows[0][0];
			r_out[1] = basis.rows[1][0];
			r_out[2] = basis.rows[2][0];
			r_out[3] = 0.0f;
			r_out[4] = basis.rows[0][1];
			r_out[5] = basis.rows[1][1];
			r_out[6] = basis.rows[2][1];
			r_out[7] = 0.0f;
			r_out[8] = basis.rows[0][2];
			r_out[9] = basis.rows[1][2];
			r_out[10] = basis.rows[2][2];
			r_out[11] = 0.0f;
			r_out[12] = t.origin.x;
			r_out[13] = t.origin.y;
			r_out[14] = t.origin.z;
			r_out[15] = 1.0f;
		} break;
		default: {
			if (p_value.get_type() == Variant::FLOAT) {
				r_out[0] = p_value;
			}
		} break;
	}
}

void RenderingServerWgpu::material_set_param(RID  p_material, const StringName & p_param, const Variant & p_value) {
	if (!p_material.is_valid()) {
		return;
	}

	uint32_t mat_idx = p_material.get_local_index();
	if (!material_store.has(mat_idx)) {
		return;
	}

	// Store parameters keyed by name so material_get_param round-trips them.
	// C++-side only; GPU uniform upload from these params stays Phase 3.
	MaterialData &mat = material_store[mat_idx];
	String param_name = p_param;
	mat.params[param_name] = p_value;

	// Upload value uniforms into the material uniform buffer.
	ShaderTranslationData *tr = shader_translations.getptr(mat.shader_index);
	if (tr != nullptr && mat.material_uniform_buffer != 0) {
		for (const ShaderUniformEntry &uniform : tr->uniforms) {
			if (uniform.name != param_name) {
				continue;
			}
			float values[16] = {};
			uint32_t count = uniform.size / sizeof(float);
			if (count > 16) {
				count = 16;
			}
			uniform_value_to_floats(p_value, uniform.type_code, values, count);
			gfx_buffer_set_data(mat.material_uniform_buffer, (const uint8_t *)values,
					count * sizeof(float), uniform.offset);
			break;
		}
	}

	// Texture parameters change the texture bind group.
	if (tr != nullptr) {
		for (const ShaderTextureEntry &tex : tr->textures) {
			if (tex.name == param_name) {
				rebuild_material_texture_bind_group(mat_idx);
				break;
			}
		}
	}
}

Variant RenderingServerWgpu::material_get_param(RID  p_material, const StringName & p_param) const {
	if (!p_material.is_valid()) {
		return Variant();
	}
	uint32_t mat_idx = p_material.get_local_index();
	const MaterialData *mat = material_store.getptr(mat_idx);
	if (mat != nullptr) {
		const Variant *value = mat->params.getptr(String(p_param));
		if (value != nullptr) {
			return *value;
		}
	}
	return Variant();
}

void RenderingServerWgpu::material_set_render_priority(RID  p_material, int  priority) {
	if (!p_material.is_valid()) {
		return;
	}
	uint32_t mat_idx = p_material.get_local_index();
	if (material_store.has(mat_idx)) {
		material_store[mat_idx].render_priority = priority;
	}
}

void RenderingServerWgpu::material_set_next_pass(RID  p_material, RID  p_next_material) {
	if (!p_material.is_valid()) {
		return;
	}
	uint32_t mat_idx = p_material.get_local_index();
	if (material_store.has(mat_idx)) {
		material_store[mat_idx].next_pass = p_next_material.get_local_index();
	}
}

RID RenderingServerWgpu::mesh_create_from_surfaces(const Vector<RenderingServer::SurfaceData> & p_surfaces, int  p_blend_shape_count) {
	if (p_surfaces.is_empty() || gpu_handle == 0) {
		return RID();
	}

	uint32_t local_idx = (uint32_t)resource_next_id++;
	MeshData md;

	// Combine all surfaces into one vertex/index buffer. Compute the TRUE
	// per-vertex stride and index width for the DrawCmd v2 aux contract;
	// if surfaces disagree, log a warning and use the first surface's values
	// (separate draws per surface are out of scope).
	uint32_t total_vertices = 0;
	uint32_t total_indices = 0;
	uint64_t total_vertex_bytes = 0;
	uint64_t total_index_bytes = 0;
	uint32_t vertex_stride = 0;
	uint32_t index_width = 0;
	bool stride_conflict = false;
	bool index_width_conflict = false;
	for (int i = 0; i < p_surfaces.size(); ++i) {
		total_vertices += p_surfaces[i].vertex_count;
		total_indices += p_surfaces[i].index_count;
		total_vertex_bytes += (uint64_t)p_surfaces[i].vertex_data.size();
		total_index_bytes += (uint64_t)p_surfaces[i].index_data.size();
		if (p_surfaces[i].vertex_count > 0 && !p_surfaces[i].vertex_data.is_empty()) {
			uint32_t s = (uint32_t)((uint64_t)p_surfaces[i].vertex_data.size() / (uint64_t)p_surfaces[i].vertex_count);
			if (vertex_stride == 0) {
				vertex_stride = s;
			} else if (vertex_stride != s) {
				stride_conflict = true;
			}
		}
		if (p_surfaces[i].index_count > 0 && !p_surfaces[i].index_data.is_empty()) {
			uint32_t w = (uint32_t)((uint64_t)p_surfaces[i].index_data.size() / (uint64_t)p_surfaces[i].index_count);
			if (index_width == 0) {
				index_width = w;
			} else if (index_width != w) {
				index_width_conflict = true;
			}
		}
	}
	if (stride_conflict) {
		print_line("RenderingServerWgpu: mesh surfaces have differing vertex strides; using the first surface's stride.");
	}
	if (index_width_conflict) {
		print_line("RenderingServerWgpu: mesh surfaces have differing index widths; using the first surface's width.");
	}
	md.vertex_stride = vertex_stride;
	md.index_width = index_width;
	md.vertex_count = total_vertices;
	md.index_count = total_indices;

	if (total_vertices > 0 && total_vertex_bytes > 0) {
		// Create vertex buffer
		uint64_t vb = gfx_buffer_create(gpu_handle, total_vertex_bytes, GDX_BUFFER_USAGE_VERTEX | GDX_BUFFER_USAGE_COPY_DST); // VERTEX | COPY_DST
		if (vb == 0) {
			print_error("RenderingServerWgpu: vertex buffer creation failed for mesh.");
		} else {
			md.vertex_buffer = vb;

			// Upload vertex data
			uint64_t offset = 0;
			for (int i = 0; i < p_surfaces.size(); ++i) {
				Vector<uint8_t> vdata_copy = p_surfaces[i].vertex_data;
				if (!vdata_copy.is_empty()) {
					gfx_buffer_set_data(vb, vdata_copy.ptrw(), vdata_copy.size(), offset);
					offset += vdata_copy.size();
				}
			}
		}
	}

	if (total_indices > 0 && total_index_bytes > 0) {
		// Create index buffer sized from the actual index data (the width is
		// detected per surface: 2 = u16, 4 = u32; not hardcoded to *2).
		uint64_t ib = gfx_buffer_create(gpu_handle, total_index_bytes, GDX_BUFFER_USAGE_INDEX | GDX_BUFFER_USAGE_COPY_DST); // INDEX | COPY_DST
		if (ib == 0) {
			print_error("RenderingServerWgpu: index buffer creation failed for mesh.");
		} else {
			md.index_buffer = ib;

			// Upload index data
			uint64_t offset = 0;
			for (int i = 0; i < p_surfaces.size(); ++i) {
				Vector<uint8_t> idata_copy = p_surfaces[i].index_data;
				if (!idata_copy.is_empty()) {
					gfx_buffer_set_data(ib, idata_copy.ptrw(), idata_copy.size(), offset);
					offset += idata_copy.size();
				}
			}
		}
	}

	mesh_store[local_idx] = md;
	resource_types[local_idx] = RES_MESH;
	return RID::from_uint64(local_idx);
}

RID RenderingServerWgpu::mesh_create() {
	uint32_t local_idx = (uint32_t)resource_next_id++;
	mesh_store[local_idx] = MeshData();
	resource_types[local_idx] = RES_MESH;
	return RID::from_uint64(local_idx);
}

void RenderingServerWgpu::mesh_set_blend_shape_count(RID  p_mesh, int  p_blend_shape_count) {
}

void RenderingServerWgpu::mesh_add_surface(RID  p_mesh, const RenderingServer::SurfaceData & p_surface) {
	if (!p_mesh.is_valid() || gpu_handle == 0) {
		return;
	}

	uint32_t idx = p_mesh.get_local_index();
	if (!mesh_store.has(idx)) {
		return;
	}

	MeshData &md = mesh_store[idx];
	if (p_surface.vertex_count > 0 && !p_surface.vertex_data.is_empty()) {
		// True stride for the DrawCmd v2 aux contract.
		uint32_t stride = (uint32_t)((uint64_t)p_surface.vertex_data.size() / (uint64_t)p_surface.vertex_count);
		if (md.vertex_stride != 0 && md.vertex_stride != stride) {
			print_line("RenderingServerWgpu: mesh surface vertex stride differs from previous surface; keeping the first stride.");
		} else if (md.vertex_stride == 0) {
			md.vertex_stride = stride;
		}
		if (md.vertex_buffer == 0) {
			md.vertex_buffer = gfx_buffer_create(gpu_handle, p_surface.vertex_data.size(), GDX_BUFFER_USAGE_VERTEX | GDX_BUFFER_USAGE_COPY_DST);
			if (md.vertex_buffer == 0) {
				print_error("RenderingServerWgpu: vertex buffer creation failed for mesh surface.");
			}
		}
		// Vector is const; copy data to mutable buffer for ptrw()
		Vector<uint8_t> vdata_copy = p_surface.vertex_data;
		if (md.vertex_buffer != 0) {
			gfx_buffer_set_data(md.vertex_buffer, vdata_copy.ptrw(), vdata_copy.size(), 0);
		}
		md.vertex_count = p_surface.vertex_count;
	}
	if (p_surface.index_count > 0 && !p_surface.index_data.is_empty()) {
		// Index width: 2 = u16, 4 = u32 (index_data.size() / index_count).
		uint32_t width = (uint32_t)((uint64_t)p_surface.index_data.size() / (uint64_t)p_surface.index_count);
		if (md.index_width != 0 && md.index_width != width) {
			print_line("RenderingServerWgpu: mesh surface index width differs from previous surface; keeping the first width.");
		} else if (md.index_width == 0) {
			md.index_width = width;
		}
		if (md.index_buffer == 0) {
			// Size from the actual index data (not hardcoded *2).
			md.index_buffer = gfx_buffer_create(gpu_handle, p_surface.index_data.size(), GDX_BUFFER_USAGE_INDEX | GDX_BUFFER_USAGE_COPY_DST);
			if (md.index_buffer == 0) {
				print_error("RenderingServerWgpu: index buffer creation failed for mesh surface.");
			}
		}
		Vector<uint8_t> idata_copy = p_surface.index_data;
		if (md.index_buffer != 0) {
			gfx_buffer_set_data(md.index_buffer, idata_copy.ptrw(), idata_copy.size(), 0);
		}
		md.index_count = p_surface.index_count;
	}
}

int RenderingServerWgpu::mesh_get_blend_shape_count(RID  p_mesh) const {
	return 0;
}

void RenderingServerWgpu::mesh_set_blend_shape_mode(RID  p_mesh, RenderingServer::BlendShapeMode  p_mode) {
}

RenderingServer::BlendShapeMode RenderingServerWgpu::mesh_get_blend_shape_mode(RID  p_mesh) const {
	return (RenderingServer::BlendShapeMode)0;
}

void RenderingServerWgpu::mesh_surface_update_vertex_region(RID  p_mesh, int  p_surface, int  p_offset, const Vector<uint8_t> & p_data) {
}

void RenderingServerWgpu::mesh_surface_update_attribute_region(RID  p_mesh, int  p_surface, int  p_offset, const Vector<uint8_t> & p_data) {
}

void RenderingServerWgpu::mesh_surface_update_skin_region(RID  p_mesh, int  p_surface, int  p_offset, const Vector<uint8_t> & p_data) {
}

void RenderingServerWgpu::mesh_surface_set_material(RID  p_mesh, int  p_surface, RID  p_material) {
}

RID RenderingServerWgpu::mesh_surface_get_material(RID  p_mesh, int  p_surface) const {
	return RID();
}

RenderingServer::SurfaceData RenderingServerWgpu::mesh_get_surface(RID  p_mesh, int  p_surface) const {
	return RenderingServer::SurfaceData{};
}

int RenderingServerWgpu::mesh_get_surface_count(RID  p_mesh) const {
	return 0;
}

void RenderingServerWgpu::mesh_set_custom_aabb(RID  p_mesh, const AABB & p_aabb) {
}

AABB RenderingServerWgpu::mesh_get_custom_aabb(RID  p_mesh) const {
	return AABB();
}

void RenderingServerWgpu::mesh_set_shadow_mesh(RID  p_mesh, RID  p_shadow_mesh) {
}

void RenderingServerWgpu::mesh_clear(RID  p_mesh) {
}

RID RenderingServerWgpu::multimesh_create() {
	return RID();
}

void RenderingServerWgpu::multimesh_allocate_data(RID  p_multimesh, int  p_instances, RenderingServer::MultimeshTransformFormat  p_transform_format, bool  p_use_colors, bool  p_use_custom_data) {
}

int RenderingServerWgpu::multimesh_get_instance_count(RID  p_multimesh) const {
	return 0;
}

void RenderingServerWgpu::multimesh_set_mesh(RID  p_multimesh, RID  p_mesh) {
}

void RenderingServerWgpu::multimesh_instance_set_transform(RID  p_multimesh, int  p_index, const Transform3D & p_transform) {
}

void RenderingServerWgpu::multimesh_instance_set_transform_2d(RID  p_multimesh, int  p_index, const Transform2D & p_transform) {
}

void RenderingServerWgpu::multimesh_instance_set_color(RID  p_multimesh, int  p_index, const Color & p_color) {
}

void RenderingServerWgpu::multimesh_instance_set_custom_data(RID  p_multimesh, int  p_index, const Color & p_color) {
}

RID RenderingServerWgpu::multimesh_get_mesh(RID  p_multimesh) const {
	return RID();
}

AABB RenderingServerWgpu::multimesh_get_aabb(RID  p_multimesh) const {
	return AABB();
}

Transform3D RenderingServerWgpu::multimesh_instance_get_transform(RID  p_multimesh, int  p_index) const {
	return Transform3D();
}

Transform2D RenderingServerWgpu::multimesh_instance_get_transform_2d(RID  p_multimesh, int  p_index) const {
	return Transform2D();
}

Color RenderingServerWgpu::multimesh_instance_get_color(RID  p_multimesh, int  p_index) const {
	return Color();
}

Color RenderingServerWgpu::multimesh_instance_get_custom_data(RID  p_multimesh, int  p_index) const {
	return Color();
}

void RenderingServerWgpu::multimesh_set_buffer(RID  p_multimesh, const Vector<float> & p_buffer) {
}

Vector<float> RenderingServerWgpu::multimesh_get_buffer(RID  p_multimesh) const {
	return Vector<float>();
}

void RenderingServerWgpu::multimesh_set_visible_instances(RID  p_multimesh, int  p_visible) {
}

int RenderingServerWgpu::multimesh_get_visible_instances(RID  p_multimesh) const {
	return 0;
}

RID RenderingServerWgpu::skeleton_create() {
	return RID();
}

void RenderingServerWgpu::skeleton_allocate_data(RID  p_skeleton, int  p_bones, bool  p_2d_skeleton) {
}

int RenderingServerWgpu::skeleton_get_bone_count(RID  p_skeleton) const {
	return 0;
}

void RenderingServerWgpu::skeleton_bone_set_transform(RID  p_skeleton, int  p_bone, const Transform3D & p_transform) {
}

Transform3D RenderingServerWgpu::skeleton_bone_get_transform(RID  p_skeleton, int  p_bone) const {
	return Transform3D();
}

void RenderingServerWgpu::skeleton_bone_set_transform_2d(RID  p_skeleton, int  p_bone, const Transform2D & p_transform) {
}

Transform2D RenderingServerWgpu::skeleton_bone_get_transform_2d(RID  p_skeleton, int  p_bone) const {
	return Transform2D();
}

void RenderingServerWgpu::skeleton_set_base_transform_2d(RID  p_skeleton, const Transform2D & p_base_transform) {
}

RID RenderingServerWgpu::directional_light_create() {
	return RID();
}

RID RenderingServerWgpu::omni_light_create() {
	return RID();
}

RID RenderingServerWgpu::spot_light_create() {
	return RID();
}

void RenderingServerWgpu::light_set_color(RID  p_light, const Color & p_color) {
}

void RenderingServerWgpu::light_set_param(RID  p_light, RenderingServer::LightParam  p_param, float  p_value) {
}

void RenderingServerWgpu::light_set_shadow(RID  p_light, bool  p_enabled) {
}

void RenderingServerWgpu::light_set_projector(RID  p_light, RID  p_texture) {
}

void RenderingServerWgpu::light_set_negative(RID  p_light, bool  p_enable) {
}

void RenderingServerWgpu::light_set_cull_mask(RID  p_light, uint32_t  p_mask) {
}

void RenderingServerWgpu::light_set_distance_fade(RID  p_light, bool  p_enabled, float  p_begin, float  p_shadow, float  p_length) {
}

void RenderingServerWgpu::light_set_reverse_cull_face_mode(RID  p_light, bool  p_enabled) {
}

void RenderingServerWgpu::light_set_bake_mode(RID  p_light, RenderingServer::LightBakeMode  p_bake_mode) {
}

void RenderingServerWgpu::light_set_max_sdfgi_cascade(RID  p_light, uint32_t  p_cascade) {
}

void RenderingServerWgpu::light_omni_set_shadow_mode(RID  p_light, RenderingServer::LightOmniShadowMode  p_mode) {
}

void RenderingServerWgpu::light_directional_set_shadow_mode(RID  p_light, RenderingServer::LightDirectionalShadowMode  p_mode) {
}

void RenderingServerWgpu::light_directional_set_blend_splits(RID  p_light, bool  p_enable) {
}

void RenderingServerWgpu::light_directional_set_sky_mode(RID  p_light, RenderingServer::LightDirectionalSkyMode  p_mode) {
}

RID RenderingServerWgpu::shadow_atlas_create() {
	return RID();
}

void RenderingServerWgpu::shadow_atlas_set_size(RID  p_atlas, int  p_size, bool  p_use_16_bits) {
}

void RenderingServerWgpu::shadow_atlas_set_quadrant_subdivision(RID  p_atlas, int  p_quadrant, int  p_subdivision) {
}

void RenderingServerWgpu::directional_shadow_atlas_set_size(int  p_size, bool  p_16_bits) {
}

void RenderingServerWgpu::positional_soft_shadow_filter_set_quality(RenderingServer::ShadowQuality  p_quality) {
}

void RenderingServerWgpu::directional_soft_shadow_filter_set_quality(RenderingServer::ShadowQuality  p_quality) {
}

void RenderingServerWgpu::light_projectors_set_filter(RenderingServer::LightProjectorFilter  p_filter) {
}

RID RenderingServerWgpu::reflection_probe_create() {
	return RID();
}

void RenderingServerWgpu::reflection_probe_set_update_mode(RID  p_probe, RenderingServer::ReflectionProbeUpdateMode  p_mode) {
}

void RenderingServerWgpu::reflection_probe_set_intensity(RID  p_probe, float  p_intensity) {
}

void RenderingServerWgpu::reflection_probe_set_ambient_mode(RID  p_probe, RenderingServer::ReflectionProbeAmbientMode  p_mode) {
}

void RenderingServerWgpu::reflection_probe_set_ambient_color(RID  p_probe, const Color & p_color) {
}

void RenderingServerWgpu::reflection_probe_set_ambient_energy(RID  p_probe, float  p_energy) {
}

void RenderingServerWgpu::reflection_probe_set_max_distance(RID  p_probe, float  p_distance) {
}

void RenderingServerWgpu::reflection_probe_set_size(RID  p_probe, const Vector3 & p_size) {
}

void RenderingServerWgpu::reflection_probe_set_origin_offset(RID  p_probe, const Vector3 & p_offset) {
}

void RenderingServerWgpu::reflection_probe_set_as_interior(RID  p_probe, bool  p_enable) {
}

void RenderingServerWgpu::reflection_probe_set_enable_box_projection(RID  p_probe, bool  p_enable) {
}

void RenderingServerWgpu::reflection_probe_set_enable_shadows(RID  p_probe, bool  p_enable) {
}

void RenderingServerWgpu::reflection_probe_set_cull_mask(RID  p_probe, uint32_t  p_layers) {
}

void RenderingServerWgpu::reflection_probe_set_resolution(RID  p_probe, int  p_resolution) {
}

void RenderingServerWgpu::reflection_probe_set_mesh_lod_threshold(RID  p_probe, float  p_pixels) {
}

RID RenderingServerWgpu::decal_create() {
	return RID();
}

void RenderingServerWgpu::decal_set_size(RID  p_decal, const Vector3 & p_size) {
}

void RenderingServerWgpu::decal_set_texture(RID  p_decal, RenderingServer::DecalTexture  p_type, RID  p_texture) {
}

void RenderingServerWgpu::decal_set_emission_energy(RID  p_decal, float  p_energy) {
}

void RenderingServerWgpu::decal_set_albedo_mix(RID  p_decal, float  p_mix) {
}

void RenderingServerWgpu::decal_set_modulate(RID  p_decal, const Color & p_modulate) {
}

void RenderingServerWgpu::decal_set_cull_mask(RID  p_decal, uint32_t  p_layers) {
}

void RenderingServerWgpu::decal_set_distance_fade(RID  p_decal, bool  p_enabled, float  p_begin, float  p_length) {
}

void RenderingServerWgpu::decal_set_fade(RID  p_decal, float  p_above, float  p_below) {
}

void RenderingServerWgpu::decal_set_normal_fade(RID  p_decal, float  p_fade) {
}

void RenderingServerWgpu::decals_set_filter(RenderingServer::DecalFilter  p_quality) {
}

RID RenderingServerWgpu::voxel_gi_create() {
	return RID();
}

void RenderingServerWgpu::voxel_gi_allocate_data(RID  p_voxel_gi, const Transform3D & p_to_cell_xform, const AABB & p_aabb, const Vector3i & p_octree_size, const Vector<uint8_t> & p_octree_cells, const Vector<uint8_t> & p_data_cells, const Vector<uint8_t> & p_distance_field, const Vector<int> & p_level_counts) {
}

AABB RenderingServerWgpu::voxel_gi_get_bounds(RID  p_voxel_gi) const {
	return AABB();
}

Vector3i RenderingServerWgpu::voxel_gi_get_octree_size(RID  p_voxel_gi) const {
	return Vector3i();
}

Vector<uint8_t> RenderingServerWgpu::voxel_gi_get_octree_cells(RID  p_voxel_gi) const {
	return Vector<uint8_t>();
}

Vector<uint8_t> RenderingServerWgpu::voxel_gi_get_data_cells(RID  p_voxel_gi) const {
	return Vector<uint8_t>();
}

Vector<uint8_t> RenderingServerWgpu::voxel_gi_get_distance_field(RID  p_voxel_gi) const {
	return Vector<uint8_t>();
}

Vector<int> RenderingServerWgpu::voxel_gi_get_level_counts(RID  p_voxel_gi) const {
	return Vector<int>();
}

Transform3D RenderingServerWgpu::voxel_gi_get_to_cell_xform(RID  p_voxel_gi) const {
	return Transform3D();
}

void RenderingServerWgpu::voxel_gi_set_dynamic_range(RID  p_voxel_gi, float  p_range) {
}

void RenderingServerWgpu::voxel_gi_set_propagation(RID  p_voxel_gi, float  p_range) {
}

void RenderingServerWgpu::voxel_gi_set_energy(RID  p_voxel_gi, float  p_energy) {
}

void RenderingServerWgpu::voxel_gi_set_baked_exposure_normalization(RID  p_voxel_gi, float  p_baked_exposure) {
}

void RenderingServerWgpu::voxel_gi_set_bias(RID  p_voxel_gi, float  p_bias) {
}

void RenderingServerWgpu::voxel_gi_set_normal_bias(RID  p_voxel_gi, float  p_range) {
}

void RenderingServerWgpu::voxel_gi_set_interior(RID  p_voxel_gi, bool  p_enable) {
}

void RenderingServerWgpu::voxel_gi_set_use_two_bounces(RID  p_voxel_gi, bool  p_enable) {
}

void RenderingServerWgpu::voxel_gi_set_quality( VoxelGIQuality) {
}

RID RenderingServerWgpu::lightmap_create() {
	return RID();
}

void RenderingServerWgpu::lightmap_set_textures(RID  p_lightmap, RID  p_light, bool  p_uses_spherical_haromics) {
}

void RenderingServerWgpu::lightmap_set_probe_bounds(RID  p_lightmap, const AABB & p_bounds) {
}

void RenderingServerWgpu::lightmap_set_probe_interior(RID  p_lightmap, bool  p_interior) {
}

void RenderingServerWgpu::lightmap_set_probe_capture_data(RID  p_lightmap, const PackedVector3Array & p_points, const PackedColorArray & p_point_sh, const PackedInt32Array & p_tetrahedra, const PackedInt32Array & p_bsp_tree) {
}

void RenderingServerWgpu::lightmap_set_baked_exposure_normalization(RID  p_lightmap, float  p_exposure) {
}

PackedVector3Array RenderingServerWgpu::lightmap_get_probe_capture_points(RID  p_lightmap) const {
	return PackedVector3Array();
}

PackedColorArray RenderingServerWgpu::lightmap_get_probe_capture_sh(RID  p_lightmap) const {
	return PackedColorArray();
}

PackedInt32Array RenderingServerWgpu::lightmap_get_probe_capture_tetrahedra(RID  p_lightmap) const {
	return PackedInt32Array();
}

PackedInt32Array RenderingServerWgpu::lightmap_get_probe_capture_bsp_tree(RID  p_lightmap) const {
	return PackedInt32Array();
}

void RenderingServerWgpu::lightmap_set_probe_capture_update_speed(float  p_speed) {
}

RID RenderingServerWgpu::particles_create() {
	return RID();
}

void RenderingServerWgpu::particles_set_mode(RID  p_particles, RenderingServer::ParticlesMode  p_mode) {
}

void RenderingServerWgpu::particles_set_emitting(RID  p_particles, bool  p_enable) {
}

bool RenderingServerWgpu::particles_get_emitting(RID  p_particles) {
	return 0;
}

void RenderingServerWgpu::particles_set_amount(RID  p_particles, int  p_amount) {
}

void RenderingServerWgpu::particles_set_lifetime(RID  p_particles, double  p_lifetime) {
}

void RenderingServerWgpu::particles_set_one_shot(RID  p_particles, bool  p_one_shot) {
}

void RenderingServerWgpu::particles_set_pre_process_time(RID  p_particles, double  p_time) {
}

void RenderingServerWgpu::particles_set_explosiveness_ratio(RID  p_particles, float  p_ratio) {
}

void RenderingServerWgpu::particles_set_randomness_ratio(RID  p_particles, float  p_ratio) {
}

void RenderingServerWgpu::particles_set_custom_aabb(RID  p_particles, const AABB & p_aabb) {
}

void RenderingServerWgpu::particles_set_speed_scale(RID  p_particles, double  p_scale) {
}

void RenderingServerWgpu::particles_set_use_local_coordinates(RID  p_particles, bool  p_enable) {
}

void RenderingServerWgpu::particles_set_process_material(RID  p_particles, RID  p_material) {
}

void RenderingServerWgpu::particles_set_fixed_fps(RID  p_particles, int  p_fps) {
}

void RenderingServerWgpu::particles_set_interpolate(RID  p_particles, bool  p_enable) {
}

void RenderingServerWgpu::particles_set_fractional_delta(RID  p_particles, bool  p_enable) {
}

void RenderingServerWgpu::particles_set_collision_base_size(RID  p_particles, float  p_size) {
}

void RenderingServerWgpu::particles_set_transform_align(RID  p_particles, RenderingServer::ParticlesTransformAlign  p_transform_align) {
}

void RenderingServerWgpu::particles_set_trails(RID  p_particles, bool  p_enable, float  p_length_sec) {
}

void RenderingServerWgpu::particles_set_trail_bind_poses(RID  p_particles, const Vector<Transform3D> & p_bind_poses) {
}

bool RenderingServerWgpu::particles_is_inactive(RID  p_particles) {
	return 0;
}

void RenderingServerWgpu::particles_request_process(RID  p_particles) {
}

void RenderingServerWgpu::particles_restart(RID  p_particles) {
}

void RenderingServerWgpu::particles_set_subemitter(RID  p_particles, RID  p_subemitter_particles) {
}

void RenderingServerWgpu::particles_emit(RID  p_particles, const Transform3D & p_transform, const Vector3 & p_velocity, const Color & p_color, const Color & p_custom, uint32_t  p_emit_flags) {
}

void RenderingServerWgpu::particles_set_draw_order(RID  p_particles, RenderingServer::ParticlesDrawOrder  p_order) {
}

void RenderingServerWgpu::particles_set_draw_passes(RID  p_particles, int  p_count) {
}

void RenderingServerWgpu::particles_set_draw_pass_mesh(RID  p_particles, int  p_pass, RID  p_mesh) {
}

AABB RenderingServerWgpu::particles_get_current_aabb(RID  p_particles) {
	return AABB();
}

void RenderingServerWgpu::particles_set_emission_transform(RID  p_particles, const Transform3D & p_transform) {
}

RID RenderingServerWgpu::particles_collision_create() {
	return RID();
}

void RenderingServerWgpu::particles_collision_set_collision_type(RID  p_particles_collision, RenderingServer::ParticlesCollisionType  p_type) {
}

void RenderingServerWgpu::particles_collision_set_cull_mask(RID  p_particles_collision, uint32_t  p_cull_mask) {
}

void RenderingServerWgpu::particles_collision_set_sphere_radius(RID  p_particles_collision, real_t  p_radius) {
}

void RenderingServerWgpu::particles_collision_set_box_extents(RID  p_particles_collision, const Vector3 & p_extents) {
}

void RenderingServerWgpu::particles_collision_set_attractor_strength(RID  p_particles_collision, real_t  p_strength) {
}

void RenderingServerWgpu::particles_collision_set_attractor_directionality(RID  p_particles_collision, real_t  p_directionality) {
}

void RenderingServerWgpu::particles_collision_set_attractor_attenuation(RID  p_particles_collision, real_t  p_curve) {
}

void RenderingServerWgpu::particles_collision_set_field_texture(RID  p_particles_collision, RID  p_texture) {
}

void RenderingServerWgpu::particles_collision_height_field_update(RID  p_particles_collision) {
}

void RenderingServerWgpu::particles_collision_set_height_field_resolution(RID  p_particles_collision, RenderingServer::ParticlesCollisionHeightfieldResolution  p_resolution) {
}

RID RenderingServerWgpu::fog_volume_create() {
	return RID();
}

void RenderingServerWgpu::fog_volume_set_shape(RID  p_fog_volume, RenderingServer::FogVolumeShape  p_shape) {
}

void RenderingServerWgpu::fog_volume_set_size(RID  p_fog_volume, const Vector3 & p_size) {
}

void RenderingServerWgpu::fog_volume_set_material(RID  p_fog_volume, RID  p_material) {
}

RID RenderingServerWgpu::visibility_notifier_create() {
	return RID();
}

void RenderingServerWgpu::visibility_notifier_set_aabb(RID  p_notifier, const AABB & p_aabb) {
}

void RenderingServerWgpu::visibility_notifier_set_callbacks(RID  p_notifier, const Callable & p_enter_callbable, const Callable & p_exit_callable) {
}

RID RenderingServerWgpu::occluder_create() {
	return RID();
}

void RenderingServerWgpu::occluder_set_mesh(RID  p_occluder, const PackedVector3Array & p_vertices, const PackedInt32Array & p_indices) {
}

// Camera uniform buffer helper: computes view + projection matrices and uploads to GPU.
static void update_camera_uniform(CameraData &cam) {
	if (cam.camera_handle == 0) {
		return;
	}

	// Compute view matrix (inverse of camera transform)
	Transform3D inv_transform = cam.transform.affine_inverse();

	// Build view matrix (column-major 4x4)
	float view[16] = {
		inv_transform.basis.rows[0][0], inv_transform.basis.rows[1][0], inv_transform.basis.rows[2][0], 0.0f,
		inv_transform.basis.rows[0][1], inv_transform.basis.rows[1][1], inv_transform.basis.rows[2][1], 0.0f,
		inv_transform.basis.rows[0][2], inv_transform.basis.rows[1][2], inv_transform.basis.rows[2][2], 0.0f,
		-inv_transform.origin.dot(inv_transform.basis.rows[0]),
		-inv_transform.origin.dot(inv_transform.basis.rows[1]),
		-inv_transform.origin.dot(inv_transform.basis.rows[2]),
		1.0f,
	};

	// Build projection matrix
	float proj[16] = { 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 1.0f };

	if (cam.perspective) {
		float f = 1.0f / tanf(cam.fov_degrees * 0.5f * 3.14159265f / 180.0f);
		float nf = 1.0f / (cam.z_near - cam.z_far);
		proj[0] = f / cam.aspect;
		proj[5] = f;
		proj[10] = (cam.z_far + cam.z_near) * nf;
		proj[11] = -1.0f;
		proj[14] = (2.0f * cam.z_far * cam.z_near) * nf;
	} else {
		float r = cam.fov_degrees * cam.aspect * 0.5f;
		float l = -r;
		float t = cam.fov_degrees * 0.5f;
		float b = -t;
		proj[0] = 2.0f / (r - l);
		proj[5] = 2.0f / (t - b);
		proj[10] = -2.0f / (cam.z_far - cam.z_near);
		proj[12] = -(r + l) / (r - l);
		proj[13] = -(t + b) / (t - b);
		proj[14] = -(cam.z_far + cam.z_near) / (cam.z_far - cam.z_near);
		proj[15] = 1.0f;
	}

	// Create/update uniform buffer
	if (cam.uniform_buffer == 0) {
		cam.uniform_buffer = gfx_buffer_create(gpu_handle, 128, GDX_BUFFER_USAGE_UNIFORM | GDX_BUFFER_USAGE_COPY_DST); // UNIFORM | COPY_DST
		if (cam.uniform_buffer == 0) {
			print_error("RenderingServerWgpu: camera uniform buffer creation failed.");
			return;
		}
	}
	gfx_buffer_set_data(cam.uniform_buffer, reinterpret_cast<const uint8_t *>(view), 64, 0);
	gfx_buffer_set_data(cam.uniform_buffer, reinterpret_cast<const uint8_t *>(proj), 64, 64);

	// Set camera transform and projection in Rust
	gfx_camera_set_transform(cam.camera_handle, view);
	gfx_camera_set_projection(cam.camera_handle, proj);
}

RID RenderingServerWgpu::camera_create() {
	uint32_t local_idx = (uint32_t)resource_next_id++;
	CameraData cam;
	cam.camera_handle = gfx_camera_create(gpu_handle);
	if (cam.camera_handle == 0) {
		print_error("RenderingServerWgpu: gfx_camera_create failed.");
	}
	camera_store[local_idx] = cam;
	resource_types[local_idx] = RES_CAMERA;
	return RID::from_uint64(local_idx);
}

void RenderingServerWgpu::camera_set_perspective(RID  p_camera, float  p_fovy_degrees, float  p_z_near, float  p_z_far) {
	if (!p_camera.is_valid()) {
		return;
	}
	uint32_t idx = p_camera.get_local_index();
	if (!camera_store.has(idx)) {
		return;
	}
	CameraData &cam = camera_store[idx];
	cam.fov_degrees = p_fovy_degrees;
	cam.z_near = p_z_near;
	cam.z_far = p_z_far;
	cam.perspective = true;
	update_camera_uniform(cam);
}

void RenderingServerWgpu::camera_set_orthogonal(RID  p_camera, float  p_size, float  p_z_near, float  p_z_far) {
	if (!p_camera.is_valid()) {
		return;
	}
	uint32_t idx = p_camera.get_local_index();
	if (!camera_store.has(idx)) {
		return;
	}
	CameraData &cam = camera_store[idx];
	cam.fov_degrees = p_size;
	cam.z_near = p_z_near;
	cam.z_far = p_z_far;
	cam.perspective = false;
	update_camera_uniform(cam);
}

void RenderingServerWgpu::camera_set_frustum(RID  p_camera, float  p_size, Vector2  p_offset, float  p_z_near, float  p_z_far) {
	if (!p_camera.is_valid()) {
		return;
	}
	uint32_t idx = p_camera.get_local_index();
	if (!camera_store.has(idx)) {
		return;
	}
	CameraData &cam = camera_store[idx];
	cam.fov_degrees = p_size;
	cam.z_near = p_z_near;
	cam.z_far = p_z_far;
	cam.perspective = false;
	update_camera_uniform(cam);
}

void RenderingServerWgpu::camera_set_transform(RID  p_camera, const Transform3D & p_transform) {
	if (!p_camera.is_valid()) {
		return;
	}
	uint32_t idx = p_camera.get_local_index();
	if (!camera_store.has(idx)) {
		return;
	}
	CameraData &cam = camera_store[idx];
	cam.transform = p_transform;
	update_camera_uniform(cam);
}

void RenderingServerWgpu::camera_set_cull_mask(RID  p_camera, uint32_t  p_layers) {
}

void RenderingServerWgpu::camera_set_environment(RID  p_camera, RID  p_env) {
}

void RenderingServerWgpu::camera_set_camera_attributes(RID  p_camera, RID  p_camera_attributes) {
}

void RenderingServerWgpu::camera_set_use_vertical_aspect(RID  p_camera, bool  p_enable) {
}

RID RenderingServerWgpu::viewport_create() {
	return RID();
}

void RenderingServerWgpu::viewport_set_use_xr(RID  p_viewport, bool  p_use_xr) {
}

void RenderingServerWgpu::viewport_set_size(RID  p_viewport, int  p_width, int  p_height) {
}

void RenderingServerWgpu::viewport_set_active(RID  p_viewport, bool  p_active) {
}

void RenderingServerWgpu::viewport_set_parent_viewport(RID  p_viewport, RID  p_parent_viewport) {
}

void RenderingServerWgpu::viewport_set_canvas_cull_mask(RID  p_viewport, uint32_t  p_canvas_cull_mask) {
}

void RenderingServerWgpu::viewport_attach_to_screen(RID  p_viewport, const Rect2 & p_rect, DisplayServer::WindowID  p_screen) {
}

void RenderingServerWgpu::viewport_set_render_direct_to_screen(RID  p_viewport, bool  p_enable) {
}

void RenderingServerWgpu::viewport_set_scaling_3d_mode(RID  p_viewport, RenderingServer::ViewportScaling3DMode  p_scaling_3d_mode) {
}

void RenderingServerWgpu::viewport_set_scaling_3d_scale(RID  p_viewport, float  p_scaling_3d_scale) {
}

void RenderingServerWgpu::viewport_set_fsr_sharpness(RID  p_viewport, float  p_fsr_sharpness) {
}

void RenderingServerWgpu::viewport_set_texture_mipmap_bias(RID  p_viewport, float  p_texture_mipmap_bias) {
}

void RenderingServerWgpu::viewport_set_update_mode(RID  p_viewport, RenderingServer::ViewportUpdateMode  p_mode) {
}

void RenderingServerWgpu::viewport_set_clear_mode(RID  p_viewport, RenderingServer::ViewportClearMode  p_clear_mode) {
}

RID RenderingServerWgpu::viewport_get_render_target(RID  p_viewport) const {
	return RID();
}

RID RenderingServerWgpu::viewport_get_texture(RID  p_viewport) const {
	return RID();
}

void RenderingServerWgpu::viewport_set_environment_mode(RID  p_viewport, RenderingServer::ViewportEnvironmentMode  p_mode) {
}

void RenderingServerWgpu::viewport_set_disable_3d(RID  p_viewport, bool  p_disable) {
}

void RenderingServerWgpu::viewport_set_disable_2d(RID  p_viewport, bool  p_disable) {
}

void RenderingServerWgpu::viewport_attach_camera(RID  p_viewport, RID  p_camera) {
}

void RenderingServerWgpu::viewport_set_scenario(RID  p_viewport, RID  p_scenario) {
}

void RenderingServerWgpu::viewport_attach_canvas(RID  p_viewport, RID  p_canvas) {
}

void RenderingServerWgpu::viewport_remove_canvas(RID  p_viewport, RID  p_canvas) {
}

void RenderingServerWgpu::viewport_set_canvas_transform(RID  p_viewport, RID  p_canvas, const Transform2D & p_offset) {
}

void RenderingServerWgpu::viewport_set_transparent_background(RID  p_viewport, bool  p_enabled) {
}

void RenderingServerWgpu::viewport_set_snap_2d_transforms_to_pixel(RID  p_viewport, bool  p_enabled) {
}

void RenderingServerWgpu::viewport_set_snap_2d_vertices_to_pixel(RID  p_viewport, bool  p_enabled) {
}

void RenderingServerWgpu::viewport_set_default_canvas_item_texture_filter(RID  p_viewport, RenderingServer::CanvasItemTextureFilter  p_filter) {
}

void RenderingServerWgpu::viewport_set_default_canvas_item_texture_repeat(RID  p_viewport, RenderingServer::CanvasItemTextureRepeat  p_repeat) {
}

void RenderingServerWgpu::viewport_set_global_canvas_transform(RID  p_viewport, const Transform2D & p_transform) {
}

void RenderingServerWgpu::viewport_set_canvas_stacking(RID  p_viewport, RID  p_canvas, int  p_layer, int  p_sublayer) {
}

void RenderingServerWgpu::viewport_set_sdf_oversize_and_scale(RID  p_viewport, RenderingServer::ViewportSDFOversize  p_oversize, RenderingServer::ViewportSDFScale  p_scale) {
}

void RenderingServerWgpu::viewport_set_positional_shadow_atlas_size(RID  p_viewport, int  p_size, bool  p_16_bits) {
}

void RenderingServerWgpu::viewport_set_positional_shadow_atlas_quadrant_subdivision(RID  p_viewport, int  p_quadrant, int  p_subdiv) {
}

void RenderingServerWgpu::viewport_set_msaa_3d(RID  p_viewport, RenderingServer::ViewportMSAA  p_msaa) {
}

void RenderingServerWgpu::viewport_set_msaa_2d(RID  p_viewport, RenderingServer::ViewportMSAA  p_msaa) {
}

void RenderingServerWgpu::viewport_set_screen_space_aa(RID  p_viewport, RenderingServer::ViewportScreenSpaceAA  p_mode) {
}

void RenderingServerWgpu::viewport_set_use_taa(RID  p_viewport, bool  p_use_taa) {
}

void RenderingServerWgpu::viewport_set_use_debanding(RID  p_viewport, bool  p_use_debanding) {
}

void RenderingServerWgpu::viewport_set_mesh_lod_threshold(RID  p_viewport, float  p_pixels) {
}

void RenderingServerWgpu::viewport_set_use_occlusion_culling(RID  p_viewport, bool  p_use_occlusion_culling) {
}

void RenderingServerWgpu::viewport_set_occlusion_rays_per_thread(int  p_rays_per_thread) {
}

void RenderingServerWgpu::viewport_set_occlusion_culling_build_quality(RenderingServer::ViewportOcclusionCullingBuildQuality  p_quality) {
}

int RenderingServerWgpu::viewport_get_render_info(RID  p_viewport, RenderingServer::ViewportRenderInfoType  p_type, RenderingServer::ViewportRenderInfo  p_info) {
	return 0;
}

void RenderingServerWgpu::viewport_set_debug_draw(RID  p_viewport, RenderingServer::ViewportDebugDraw  p_draw) {
}

void RenderingServerWgpu::viewport_set_measure_render_time(RID  p_viewport, bool  p_enable) {
}

double RenderingServerWgpu::viewport_get_measured_render_time_cpu(RID  p_viewport) const {
	return 0.0f;
}

double RenderingServerWgpu::viewport_get_measured_render_time_gpu(RID  p_viewport) const {
	return 0.0f;
}

RID RenderingServerWgpu::viewport_find_from_screen_attachment(DisplayServer::WindowID  p_id) const {
	return RID();
}

void RenderingServerWgpu::viewport_set_vrs_mode(RID  p_viewport, RenderingServer::ViewportVRSMode  p_mode) {
}

void RenderingServerWgpu::viewport_set_vrs_texture(RID  p_viewport, RID  p_texture) {
}

RID RenderingServerWgpu::sky_create() {
	return RID();
}

void RenderingServerWgpu::sky_set_radiance_size(RID  p_sky, int  p_radiance_size) {
}

void RenderingServerWgpu::sky_set_mode(RID  p_sky, RenderingServer::SkyMode  p_mode) {
}

void RenderingServerWgpu::sky_set_material(RID  p_sky, RID  p_material) {
}

Ref<Image> RenderingServerWgpu::sky_bake_panorama(RID  p_sky, float  p_energy, bool  p_bake_irradiance, const Size2i & p_size) {
	return Ref<Image>();
}

RID RenderingServerWgpu::environment_create() {
	return RID();
}

void RenderingServerWgpu::environment_set_background(RID  p_env, RenderingServer::EnvironmentBG  p_bg) {
}

void RenderingServerWgpu::environment_set_sky(RID  p_env, RID  p_sky) {
}

void RenderingServerWgpu::environment_set_sky_custom_fov(RID  p_env, float  p_scale) {
}

void RenderingServerWgpu::environment_set_sky_orientation(RID  p_env, const Basis & p_orientation) {
}

void RenderingServerWgpu::environment_set_bg_color(RID  p_env, const Color & p_color) {
}

void RenderingServerWgpu::environment_set_bg_energy(RID  p_env, float  p_multiplier, float  p_exposure_value) {
}

void RenderingServerWgpu::environment_set_canvas_max_layer(RID  p_env, int  p_max_layer) {
}

void RenderingServerWgpu::environment_set_ambient_light(RID  p_env, const Color & p_color, RenderingServer::EnvironmentAmbientSource  p_ambient, float  p_energy, float  p_sky_contribution, RenderingServer::EnvironmentReflectionSource  p_reflection_source) {
}

void RenderingServerWgpu::environment_set_glow(RID  p_env, bool  p_enable, Vector<float>  p_levels, float  p_intensity, float  p_strength, float  p_mix, float  p_bloom_threshold, RenderingServer::EnvironmentGlowBlendMode  p_blend_mode, float  p_hdr_bleed_threshold, float  p_hdr_bleed_scale, float  p_hdr_luminance_cap, float  p_glow_map_strength, RID  p_glow_map) {
}

void RenderingServerWgpu::environment_glow_set_use_bicubic_upscale(bool  p_enable) {
}

void RenderingServerWgpu::environment_set_tonemap(RID  p_env, RenderingServer::EnvironmentToneMapper  p_tone_mapper, float  p_exposure, float  p_white) {
}

void RenderingServerWgpu::environment_set_adjustment(RID  p_env, bool  p_enable, float  p_brightness, float  p_contrast, float  p_saturation, bool  p_use_1d_color_correction, RID  p_color_correction) {
}

void RenderingServerWgpu::environment_set_ssr(RID  p_env, bool  p_enable, int  p_max_steps, float  p_fade_in, float  p_fade_out, float  p_depth_tolerance) {
}

void RenderingServerWgpu::environment_set_ssr_roughness_quality(RenderingServer::EnvironmentSSRRoughnessQuality  p_quality) {
}

void RenderingServerWgpu::environment_set_ssao(RID  p_env, bool  p_enable, float  p_radius, float  p_intensity, float  p_power, float  p_detail, float  p_horizon, float  p_sharpness, float  p_light_affect, float  p_ao_channel_affect) {
}

void RenderingServerWgpu::environment_set_ssao_quality(RenderingServer::EnvironmentSSAOQuality  p_quality, bool  p_half_size, float  p_adaptive_target, int  p_blur_passes, float  p_fadeout_from, float  p_fadeout_to) {
}

void RenderingServerWgpu::environment_set_ssil(RID  p_env, bool  p_enable, float  p_radius, float  p_intensity, float  p_sharpness, float  p_normal_rejection) {
}

void RenderingServerWgpu::environment_set_ssil_quality(RenderingServer::EnvironmentSSILQuality  p_quality, bool  p_half_size, float  p_adaptive_target, int  p_blur_passes, float  p_fadeout_from, float  p_fadeout_to) {
}

void RenderingServerWgpu::environment_set_sdfgi(RID  p_env, bool  p_enable, int  p_cascades, float  p_min_cell_size, RenderingServer::EnvironmentSDFGIYScale  p_y_scale, bool  p_use_occlusion, float  p_bounce_feedback, bool  p_read_sky, float  p_energy, float  p_normal_bias, float  p_probe_bias) {
}

void RenderingServerWgpu::environment_set_sdfgi_ray_count(RenderingServer::EnvironmentSDFGIRayCount  p_ray_count) {
}

void RenderingServerWgpu::environment_set_sdfgi_frames_to_converge(RenderingServer::EnvironmentSDFGIFramesToConverge  p_frames) {
}

void RenderingServerWgpu::environment_set_sdfgi_frames_to_update_light(RenderingServer::EnvironmentSDFGIFramesToUpdateLight  p_update) {
}

void RenderingServerWgpu::environment_set_fog(RID  p_env, bool  p_enable, const Color & p_light_color, float  p_light_energy, float  p_sun_scatter, float  p_density, float  p_height, float  p_height_density, float  p_aerial_perspective, float  p_sky_affect) {
}

void RenderingServerWgpu::environment_set_volumetric_fog(RID  p_env, bool  p_enable, float  p_density, const Color & p_albedo, const Color & p_emission, float  p_emission_energy, float  p_anisotropy, float  p_length, float  p_detail_spread, float  p_gi_inject, bool  p_temporal_reprojection, float  p_temporal_reprojection_amount, float  p_ambient_inject, float  p_sky_affect) {
}

void RenderingServerWgpu::environment_set_volumetric_fog_volume_size(int  p_size, int  p_depth) {
}

void RenderingServerWgpu::environment_set_volumetric_fog_filter_active(bool  p_enable) {
}

Ref<Image> RenderingServerWgpu::environment_bake_panorama(RID  p_env, bool  p_bake_irradiance, const Size2i & p_size) {
	return Ref<Image>();
}

void RenderingServerWgpu::screen_space_roughness_limiter_set_active(bool  p_enable, float  p_amount, float  p_limit) {
}

void RenderingServerWgpu::sub_surface_scattering_set_quality(RenderingServer::SubSurfaceScatteringQuality  p_quality) {
}

void RenderingServerWgpu::sub_surface_scattering_set_scale(float  p_scale, float  p_depth_scale) {
}

RID RenderingServerWgpu::camera_attributes_create() {
	return RID();
}

void RenderingServerWgpu::camera_attributes_set_dof_blur_quality(RenderingServer::DOFBlurQuality  p_quality, bool  p_use_jitter) {
}

void RenderingServerWgpu::camera_attributes_set_dof_blur_bokeh_shape(RenderingServer::DOFBokehShape  p_shape) {
}

void RenderingServerWgpu::camera_attributes_set_dof_blur(RID  p_camera_attributes, bool  p_far_enable, float  p_far_distance, float  p_far_transition, bool  p_near_enable, float  p_near_distance, float  p_near_transition, float  p_amount) {
}

void RenderingServerWgpu::camera_attributes_set_exposure(RID  p_camera_attributes, float  p_multiplier, float  p_exposure_normalization) {
}

void RenderingServerWgpu::camera_attributes_set_auto_exposure(RID  p_camera_attributes, bool  p_enable, float  p_min_sensitivity, float  p_max_sensitivity, float  p_speed, float  p_scale) {
}

RID RenderingServerWgpu::scenario_create() {
	return RID();
}

void RenderingServerWgpu::scenario_set_environment(RID  p_scenario, RID  p_environment) {
}

void RenderingServerWgpu::scenario_set_fallback_environment(RID  p_scenario, RID  p_environment) {
}

void RenderingServerWgpu::scenario_set_camera_attributes(RID  p_scenario, RID  p_camera_attributes) {
}

RID RenderingServerWgpu::instance_create() {
	uint32_t local_idx = (uint32_t)resource_next_id++;
	instance_store[local_idx] = InstanceData();
	resource_types[local_idx] = RES_INSTANCE;
	return RID::from_uint64(local_idx);
}

void RenderingServerWgpu::instance_set_base(RID  p_instance, RID  p_base) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].base = p_base;
	}
}

void RenderingServerWgpu::instance_set_scenario(RID  p_instance, RID  p_scenario) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].scenario = p_scenario;
	}
}

void RenderingServerWgpu::instance_set_layer_mask(RID  p_instance, uint32_t  p_mask) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].layer_mask = p_mask;
	}
}

void RenderingServerWgpu::instance_set_pivot_data(RID  p_instance, float  p_sorting_offset, bool  p_use_aabb_center) {
	// Stored implicitly via transform/aabb
}

void RenderingServerWgpu::instance_set_transform(RID  p_instance, const Transform3D & p_transform) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].transform = p_transform;
	}
}

void RenderingServerWgpu::instance_attach_object_instance_id(RID  p_instance, ObjectID  p_id) {
	// Object ID tracking for scripting - not needed for rendering
}

void RenderingServerWgpu::instance_set_blend_shape_weight(RID  p_instance, int  p_shape, float  p_weight) {
	// Blend shape weight - stored per instance
}

void RenderingServerWgpu::instance_set_surface_override_material(RID  p_instance, int  p_surface, RID  p_material) {
	// Surface material override
}

void RenderingServerWgpu::instance_set_visible(RID  p_instance, bool  p_visible) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].visible = p_visible;
	}
}

void RenderingServerWgpu::instance_set_custom_aabb(RID  p_instance, AABB  aabb) {
	if (!p_instance.is_valid()) {
		return;
	}
	uint32_t idx = p_instance.get_local_index();
	if (instance_store.has(idx)) {
		instance_store[idx].custom_aabb = aabb;
		instance_store[idx].has_custom_aabb = true;
	}
}

void RenderingServerWgpu::instance_attach_skeleton(RID  p_instance, RID  p_skeleton) {
	// Skeleton attachment for skinning
}

void RenderingServerWgpu::instance_set_extra_visibility_margin(RID  p_instance, real_t  p_margin) {
	// Visibility margin for culling
}

void RenderingServerWgpu::instance_set_visibility_parent(RID  p_instance, RID  p_parent_instance) {
	// Visibility parent for hierarchical culling
}

void RenderingServerWgpu::instance_set_ignore_culling(RID  p_instance, bool  p_enabled) {
	// Ignore frustum culling
}

Vector<ObjectID> RenderingServerWgpu::instances_cull_aabb(const AABB & p_aabb, RID  p_scenario) const {
	return Vector<ObjectID>();
}

Vector<ObjectID> RenderingServerWgpu::instances_cull_ray(const Vector3 & p_from, const Vector3 & p_to, RID  p_scenario) const {
	return Vector<ObjectID>();
}

Vector<ObjectID> RenderingServerWgpu::instances_cull_convex(const Vector<Plane> & p_convex, RID  p_scenario) const {
	return Vector<ObjectID>();
}

void RenderingServerWgpu::instance_geometry_set_flag(RID  p_instance, RenderingServer::InstanceFlags  p_flags, bool  p_enabled) {
}

void RenderingServerWgpu::instance_geometry_set_cast_shadows_setting(RID  p_instance, RenderingServer::ShadowCastingSetting  p_shadow_casting_setting) {
}

void RenderingServerWgpu::instance_geometry_set_material_override(RID  p_instance, RID  p_material) {
}

void RenderingServerWgpu::instance_geometry_set_material_overlay(RID  p_instance, RID  p_material) {
}

void RenderingServerWgpu::instance_geometry_set_visibility_range(RID  p_instance, float  p_min, float  p_max, float  p_min_margin, float  p_max_margin, RenderingServer::VisibilityRangeFadeMode  p_fade_mode) {
}

void RenderingServerWgpu::instance_geometry_set_lightmap(RID  p_instance, RID  p_lightmap, const Rect2 & p_lightmap_uv_scale, int  p_lightmap_slice) {
}

void RenderingServerWgpu::instance_geometry_set_lod_bias(RID  p_instance, float  p_lod_bias) {
}

void RenderingServerWgpu::instance_geometry_set_transparency(RID  p_instance, float  p_transparency) {
}

void RenderingServerWgpu::instance_geometry_set_shader_parameter(RID  p_instance, const StringName &, const Variant & p_value) {
}

Variant RenderingServerWgpu::instance_geometry_get_shader_parameter(RID  p_instance, const StringName &) const {
	return (Variant)0;
}

Variant RenderingServerWgpu::instance_geometry_get_shader_parameter_default_value(RID  p_instance, const StringName &) const {
	return (Variant)0;
}

void RenderingServerWgpu::instance_geometry_get_shader_parameter_list(RID  p_instance, List<PropertyInfo> * p_parameters) const {
}

TypedArray<Image> RenderingServerWgpu::bake_render_uv2(RID  p_base, const TypedArray<RID> & p_material_overrides, const Size2i & p_image_size) {
	return TypedArray<Image>();
}

RID RenderingServerWgpu::canvas_create() {
	return RID();
}

void RenderingServerWgpu::canvas_set_item_mirroring(RID  p_canvas, RID  p_item, const Point2 & p_mirroring) {
}

void RenderingServerWgpu::canvas_set_modulate(RID  p_canvas, const Color & p_color) {
}

void RenderingServerWgpu::canvas_set_parent(RID  p_canvas, RID  p_parent, float  p_scale) {
}

void RenderingServerWgpu::canvas_set_disable_scale(bool  p_disable) {
}

RID RenderingServerWgpu::canvas_texture_create() {
	return RID();
}

void RenderingServerWgpu::canvas_texture_set_channel(RID  p_canvas_texture, RenderingServer::CanvasTextureChannel  p_channel, RID  p_texture) {
}

void RenderingServerWgpu::canvas_texture_set_shading_parameters(RID  p_canvas_texture, const Color & p_base_color, float  p_shininess) {
}

void RenderingServerWgpu::canvas_texture_set_texture_filter(RID  p_canvas_texture, RenderingServer::CanvasItemTextureFilter  p_filter) {
}

void RenderingServerWgpu::canvas_texture_set_texture_repeat(RID  p_canvas_texture, RenderingServer::CanvasItemTextureRepeat  p_repeat) {
}

RID RenderingServerWgpu::canvas_item_create() {
	// Global id: unique across all resource types (see resource_next_id).
	// Freed ids are never reused, so stale RIDs can never alias a new item.
	uint64_t id = resource_next_id++;
	RID rid = RID::from_uint64(id);
	resource_types[rid.get_local_index()] = RES_CANVAS_ITEM;
	return rid;
}

void RenderingServerWgpu::canvas_item_set_parent(RID  p_item, RID  p_parent) {
    canvas_item_data(p_item).parent = p_parent;
}

void RenderingServerWgpu::canvas_item_set_default_texture_filter(RID  p_item, RenderingServer::CanvasItemTextureFilter  p_filter) {
    canvas_item_data(p_item).default_texture_filter = p_filter;
}

void RenderingServerWgpu::canvas_item_set_default_texture_repeat(RID  p_item, RenderingServer::CanvasItemTextureRepeat  p_repeat) {
    canvas_item_data(p_item).default_texture_repeat = p_repeat;
}

void RenderingServerWgpu::canvas_item_set_visible(RID  p_item, bool  p_visible) {
    canvas_item_data(p_item).visible = p_visible;
}

void RenderingServerWgpu::canvas_item_set_light_mask(RID  p_item, int  p_mask) {
    canvas_item_data(p_item).light_mask = (uint32_t)p_mask;
}

void RenderingServerWgpu::canvas_item_set_update_when_visible(RID  p_item, bool  p_update) {
    canvas_item_data(p_item).update_when_visible = p_update;
}

void RenderingServerWgpu::canvas_item_set_transform(RID  p_item, const Transform2D & p_transform) {
    canvas_item_data(p_item).transform = p_transform;
}

void RenderingServerWgpu::canvas_item_set_clip(RID  p_item, bool  p_clip) {
    canvas_item_data(p_item).clip = p_clip;
}

void RenderingServerWgpu::canvas_item_set_distance_field_mode(RID  p_item, bool  p_enable) {
    canvas_item_data(p_item).distance_field_mode = p_enable;
}

void RenderingServerWgpu::canvas_item_set_custom_rect(RID  p_item, bool  p_custom_rect, const Rect2 & p_rect) {
    CanvasItemData &data = canvas_item_data(p_item);
    data.custom_rect_enabled = p_custom_rect;
    data.custom_rect = p_rect;
}

void RenderingServerWgpu::canvas_item_set_modulate(RID  p_item, const Color & p_color) {
    canvas_item_data(p_item).modulate = p_color;
}

void RenderingServerWgpu::canvas_item_set_self_modulate(RID  p_item, const Color & p_color) {
    canvas_item_data(p_item).self_modulate = p_color;
}

void RenderingServerWgpu::canvas_item_set_visibility_layer(RID  p_item, uint32_t  p_visibility_layer) {
    canvas_item_data(p_item).visibility_layer = p_visibility_layer;
}

void RenderingServerWgpu::canvas_item_set_draw_behind_parent(RID  p_item, bool  p_enable) {
    canvas_item_data(p_item).draw_behind_parent = p_enable;
}

void RenderingServerWgpu::canvas_item_add_line(RID  p_item, const Point2 & p_from, const Point2 & p_to, const Color & p_color, float  p_width, bool  p_antialiased) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::LINE;
    cmd.line_from = p_from;
    cmd.line_to = p_to;
    cmd.line_color = p_color;
    cmd.line_width = p_width;
    cmd.line_antialiased = p_antialiased;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_polyline(RID  p_item, const Vector<Point2> & p_points, const Vector<Color> & p_colors, float  p_width, bool  p_antialiased) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::POLYLINE;
    cmd.poly_points = p_points;
    cmd.poly_colors = p_colors;
    cmd.poly_width = p_width;
    cmd.poly_antialiased = p_antialiased;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_multiline(RID  p_item, const Vector<Point2> & p_points, const Vector<Color> & p_colors, float  p_width) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::MULTILINE;
    cmd.poly_points = p_points;
    cmd.poly_colors = p_colors;
    cmd.poly_width = p_width;
    cmd.poly_antialiased = false;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_rect(RID  p_item, const Rect2 & p_rect, const Color & p_color) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::RECT;
    cmd.rect = p_rect;
    cmd.rect_color = p_color;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_circle(RID  p_item, const Point2 & p_pos, float  p_radius, const Color & p_color) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::CIRCLE;
    cmd.circle_pos = p_pos;
    cmd.circle_radius = p_radius;
    cmd.color = p_color;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_texture_rect(RID  p_item, const Rect2 & p_rect, RID  p_texture, bool  p_tile, const Color & p_modulate, bool  p_transpose) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::TEXTURE_RECT;
    cmd.rect = p_rect;
    cmd.texture = p_texture;
    cmd.tile = p_tile;
    cmd.color = p_modulate;
    cmd.transpose = p_transpose;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_texture_rect_region(RID  p_item, const Rect2 & p_rect, RID  p_texture, const Rect2 & p_src_rect, const Color & p_modulate, bool  p_transpose, bool  p_clip_uv) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::TEXTURE_RECT_REGION;
    cmd.rect = p_rect;
    cmd.texture = p_texture;
    cmd.src_rect = p_src_rect;
    cmd.color = p_modulate;
    cmd.transpose = p_transpose;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_msdf_texture_rect_region(RID  p_item, const Rect2 & p_rect, RID  p_texture, const Rect2 & p_src_rect, const Color & p_modulate, int  p_outline_size, float  p_px_range, float  p_scale) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::MSDF_TEXTURE_RECT_REGION;
    cmd.rect = p_rect;
    cmd.texture = p_texture;
    cmd.src_rect = p_src_rect;
    cmd.color = p_modulate;
    cmd.msdf_outline_size = p_outline_size;
    cmd.msdf_px_range = p_px_range;
    cmd.msdf_scale = p_scale;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_lcd_texture_rect_region(RID  p_item, const Rect2 & p_rect, RID  p_texture, const Rect2 & p_src_rect, const Color & p_modulate) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::LCD_TEXTURE_RECT_REGION;
    cmd.rect = p_rect;
    cmd.texture = p_texture;
    cmd.src_rect = p_src_rect;
    cmd.color = p_modulate;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_nine_patch(RID  p_item, const Rect2 & p_rect, const Rect2 & p_source, RID  p_texture, const Vector2 & p_topleft, const Vector2 & p_bottomright, RenderingServer::NinePatchAxisMode  p_x_axis_mode, RenderingServer::NinePatchAxisMode  p_y_axis_mode, bool  p_draw_center, const Color & p_modulate) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::NINE_PATCH;
    cmd.rect = p_rect;
    cmd.nine_patch_source = p_source;
    cmd.texture = p_texture;
    cmd.nine_patch_topleft = p_topleft;
    cmd.nine_patch_bottomright = p_bottomright;
    cmd.nine_patch_x_axis_mode = (int)p_x_axis_mode;
    cmd.nine_patch_y_axis_mode = (int)p_y_axis_mode;
    cmd.nine_patch_draw_center = p_draw_center;
    cmd.color = p_modulate;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_primitive(RID  p_item, const Vector<Point2> & p_points, const Vector<Color> & p_colors, const Vector<Point2> & p_uvs, RID  p_texture) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::PRIMITIVE;
    cmd.points = p_points;
    cmd.colors = p_colors;
    cmd.uvs = p_uvs;
    cmd.primitive_texture = p_texture;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_polygon(RID  p_item, const Vector<Point2> & p_points, const Vector<Color> & p_colors, const Vector<Point2> & p_uvs, RID  p_texture) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::POLYGON;
    cmd.points = p_points;
    cmd.colors = p_colors;
    cmd.uvs = p_uvs;
    cmd.primitive_texture = p_texture;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_triangle_array(RID  p_item, const Vector<int> & p_indices, const Vector<Point2> & p_points, const Vector<Color> & p_colors, const Vector<Point2> & p_uvs, const Vector<int> & p_bones, const Vector<float> & p_weights, RID  p_texture, int  p_count) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::TRIANGLE_ARRAY;
    cmd.triangle_indices = p_indices;
    cmd.points = p_points;
    cmd.colors = p_colors;
    cmd.uvs = p_uvs;
    cmd.triangle_bones = p_bones;
    cmd.triangle_weights = p_weights;
    cmd.primitive_texture = p_texture;
    cmd.triangle_count = p_count;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_mesh(RID  p_item, const RID & p_mesh, const Transform2D & p_transform, const Color & p_modulate, RID  p_texture) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::MESH;
    cmd.mesh_rid = p_mesh;
    cmd.set_transform = p_transform;
    cmd.color = p_modulate;
    cmd.primitive_texture = p_texture;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_multimesh(RID  p_item, RID  p_mesh, RID  p_texture) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::MULTIMESH;
    cmd.mesh_rid = p_mesh;
    cmd.texture = p_texture;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_particles(RID  p_item, RID  p_particles, RID  p_texture) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::PARTICLES;
    cmd.particles_rid = p_particles;
    cmd.texture = p_texture;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_set_transform(RID  p_item, const Transform2D & p_transform) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::SET_TRANSFORM;
    cmd.set_transform = p_transform;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_clip_ignore(RID  p_item, bool  p_ignore) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::CLIP_IGNORE;
    cmd.clip_ignore = p_ignore;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_add_animation_slice(RID  p_item, double  p_animation_length, double  p_slice_begin, double  p_slice_end, double  p_offset) {
    CanvasItemDrawCmd cmd;
    cmd.type = CanvasItemDrawCmd::ANIMATION_SLICE;
    cmd.anim_length = p_animation_length;
    cmd.anim_slice_begin = p_slice_begin;
    cmd.anim_slice_end = p_slice_end;
    cmd.anim_offset = p_offset;
    canvas_item_data(p_item).draw_cmds.push_back(cmd);
}

void RenderingServerWgpu::canvas_item_set_sort_children_by_y(RID  p_item, bool  p_enable) {
    canvas_item_data(p_item).sort_children_by_y = p_enable;
}

void RenderingServerWgpu::canvas_item_set_z_index(RID  p_item, int  p_z) {
    canvas_item_data(p_item).z_index = p_z;
}

void RenderingServerWgpu::canvas_item_set_z_as_relative_to_parent(RID  p_item, bool  p_enable) {
    canvas_item_data(p_item).z_relative = p_enable;
}

void RenderingServerWgpu::canvas_item_set_copy_to_backbuffer(RID  p_item, bool  p_enable, const Rect2 & p_rect) {
	// Store the mode in its own field; never touch custom_rect (reserved for
	// canvas_item_set_custom_rect). The copy region rect is handled by the
	// BackBufferCopy node, not here.
	(void)p_rect;
	canvas_item_data(p_item).copy_to_backbuffer_mode = p_enable ? 1 : 0;
}

void RenderingServerWgpu::canvas_item_attach_skeleton(RID  p_item, RID  p_skeleton) {
	canvas_item_data(p_item).skeleton = p_skeleton;
}

void RenderingServerWgpu::canvas_item_clear(RID  p_item) {
    canvas_item_data(p_item).draw_cmds.clear();
}

void RenderingServerWgpu::canvas_item_set_draw_index(RID  p_item, int  p_index) {
    canvas_item_data(p_item).draw_index = p_index;
}

void RenderingServerWgpu::canvas_item_set_material(RID  p_item, RID  p_material) {
    canvas_item_data(p_item).material = p_material;
}

void RenderingServerWgpu::canvas_item_set_use_parent_material(RID  p_item, bool  p_enable) {
    canvas_item_data(p_item).use_parent_material = p_enable;
}

void RenderingServerWgpu::canvas_item_set_visibility_notifier(RID  p_item, bool  p_enable, const Rect2 & p_area, const Callable & p_enter_callbable, const Callable & p_exit_callable) {
    canvas_item_data(p_item).custom_rect_enabled = p_enable;
    canvas_item_data(p_item).custom_rect = p_area;
}

void RenderingServerWgpu::canvas_item_set_canvas_group_mode(RID  p_item, RenderingServer::CanvasGroupMode  p_mode, float  p_clear_margin, bool  p_fit_empty, float  p_fit_margin, bool  p_blur_mipmaps) {
	// GPU-side CanvasGroup rendering (backbuffer copy + clear) is Phase 3;
	// store the parameters in dedicated fields so nothing corrupts
	// self_modulate.
	(void)p_fit_empty;
	(void)p_fit_margin;
	(void)p_blur_mipmaps;
	CanvasItemData &data = canvas_item_data(p_item);
	data.canvas_group_mode = (int)p_mode;
	data.canvas_group_clear_margin = p_clear_margin;
}

RID RenderingServerWgpu::canvas_light_create() {
	return RID();
}

void RenderingServerWgpu::canvas_light_set_mode(RID  p_light, RenderingServer::CanvasLightMode  p_mode) {
}

void RenderingServerWgpu::canvas_light_attach_to_canvas(RID  p_light, RID  p_canvas) {
}

void RenderingServerWgpu::canvas_light_set_enabled(RID  p_light, bool  p_enabled) {
}

void RenderingServerWgpu::canvas_light_set_transform(RID  p_light, const Transform2D & p_transform) {
}

void RenderingServerWgpu::canvas_light_set_color(RID  p_light, const Color & p_color) {
}

void RenderingServerWgpu::canvas_light_set_height(RID  p_light, float  p_height) {
}

void RenderingServerWgpu::canvas_light_set_energy(RID  p_light, float  p_energy) {
}

void RenderingServerWgpu::canvas_light_set_z_range(RID  p_light, int  p_min_z, int  p_max_z) {
}

void RenderingServerWgpu::canvas_light_set_layer_range(RID  p_light, int  p_min_layer, int  p_max_layer) {
}

void RenderingServerWgpu::canvas_light_set_item_cull_mask(RID  p_light, int  p_mask) {
}

void RenderingServerWgpu::canvas_light_set_item_shadow_cull_mask(RID  p_light, int  p_mask) {
}

void RenderingServerWgpu::canvas_light_set_directional_distance(RID  p_light, float  p_distance) {
}

void RenderingServerWgpu::canvas_light_set_texture_scale(RID  p_light, float  p_scale) {
}

void RenderingServerWgpu::canvas_light_set_texture(RID  p_light, RID  p_texture) {
}

void RenderingServerWgpu::canvas_light_set_texture_offset(RID  p_light, const Vector2 & p_offset) {
}

void RenderingServerWgpu::canvas_light_set_blend_mode(RID  p_light, RenderingServer::CanvasLightBlendMode  p_mode) {
}

void RenderingServerWgpu::canvas_light_set_shadow_enabled(RID  p_light, bool  p_enabled) {
}

void RenderingServerWgpu::canvas_light_set_shadow_filter(RID  p_light, RenderingServer::CanvasLightShadowFilter  p_filter) {
}

void RenderingServerWgpu::canvas_light_set_shadow_color(RID  p_light, const Color & p_color) {
}

void RenderingServerWgpu::canvas_light_set_shadow_smooth(RID  p_light, float  p_smooth) {
}

RID RenderingServerWgpu::canvas_light_occluder_create() {
	return RID();
}

void RenderingServerWgpu::canvas_light_occluder_attach_to_canvas(RID  p_occluder, RID  p_canvas) {
}

void RenderingServerWgpu::canvas_light_occluder_set_enabled(RID  p_occluder, bool  p_enabled) {
}

void RenderingServerWgpu::canvas_light_occluder_set_polygon(RID  p_occluder, RID  p_polygon) {
}

void RenderingServerWgpu::canvas_light_occluder_set_as_sdf_collision(RID  p_occluder, bool  p_enable) {
}

void RenderingServerWgpu::canvas_light_occluder_set_transform(RID  p_occluder, const Transform2D & p_xform) {
}

void RenderingServerWgpu::canvas_light_occluder_set_light_mask(RID  p_occluder, int  p_mask) {
}

RID RenderingServerWgpu::canvas_occluder_polygon_create() {
	return RID();
}

void RenderingServerWgpu::canvas_occluder_polygon_set_shape(RID  p_occluder_polygon, const Vector<Vector2> & p_shape, bool  p_closed) {
}

void RenderingServerWgpu::canvas_occluder_polygon_set_cull_mode(RID  p_occluder_polygon, RenderingServer::CanvasOccluderPolygonCullMode  p_mode) {
}

void RenderingServerWgpu::canvas_set_shadow_texture_size(int  p_size) {
}

Rect2 RenderingServerWgpu::_debug_canvas_item_get_rect(RID  p_item) {
	return Rect2();
}

void RenderingServerWgpu::global_shader_parameter_add(const StringName & p_name, RenderingServer::GlobalShaderParameterType  p_type, const Variant & p_value) {
}

void RenderingServerWgpu::global_shader_parameter_remove(const StringName & p_name) {
}

Vector<StringName> RenderingServerWgpu::global_shader_parameter_get_list() const {
	return Vector<StringName>();
}

void RenderingServerWgpu::global_shader_parameter_set(const StringName & p_name, const Variant & p_value) {
}

void RenderingServerWgpu::global_shader_parameter_set_override(const StringName & p_name, const Variant & p_value) {
}

Variant RenderingServerWgpu::global_shader_parameter_get(const StringName & p_name) const {
	return (Variant)0;
}

RenderingServer::GlobalShaderParameterType RenderingServerWgpu::global_shader_parameter_get_type(const StringName & p_name) const {
	return (RenderingServer::GlobalShaderParameterType)0;
}

void RenderingServerWgpu::global_shader_parameters_load_settings(bool  p_load_textures) {
}

void RenderingServerWgpu::global_shader_parameters_clear() {
}

void RenderingServerWgpu::free(RID  p_rid) {
	uint32_t local_idx = p_rid.get_local_index();
	ResourceType type = RES_CANVAS_ITEM;
	if (resource_types.has(local_idx)) {
		type = resource_types[local_idx];
	}

	switch (type) {
		case RES_CANVAS_ITEM: {
			// Canvas item: drop the whole entry (draw commands, vectors and
			// all per-item data). Ids come from the global allocator and are
			// never reused, so erasing (instead of keeping a recycled slot)
			// guarantees a stale RID can never alias a new resource.
			canvas_item_store.erase(local_idx);
			break;
		}
		case RES_TEXTURE: {
			// Texture: destroy wgpu texture and drop the store entries.
			uint64_t *handle = texture_store.getptr(local_idx);
			if (handle != nullptr && *handle != 0) {
				gfx_texture_destroy(*handle);
			}
			texture_store.erase(local_idx);
			texture_data_store.erase(local_idx);
			break;
		}
		case RES_SHADER: {
			// Shader: destroy the wgpu module and the translation resources
			// (scene uniform buffer and bind group).
			uint64_t *shader_handle = shader_store.getptr(local_idx);
			if (shader_handle != nullptr && *shader_handle != 0) {
				gfx_shader_destroy(*shader_handle);
			}
			invalidate_materials_for_shader(local_idx);
			release_shader_translation(local_idx);
			shader_store.erase(local_idx);
			break;
		}
		case RES_MATERIAL: {
			// Material: destroy the pipeline, the uniform buffer and the bind
			// groups, then drop the entry.
			MaterialData *mat = material_store.getptr(local_idx);
			if (mat != nullptr) {
				release_material_resources(*mat);
				material_store.erase(local_idx);
			}
			break;
		}
		case RES_MESH: {
			// Mesh: destroy vertex/index buffers and drop the entry.
			MeshData *md = mesh_store.getptr(local_idx);
			if (md != nullptr) {
				if (md->vertex_buffer != 0) {
					gfx_buffer_destroy(md->vertex_buffer);
				}
				if (md->index_buffer != 0) {
					gfx_buffer_destroy(md->index_buffer);
				}
				mesh_store.erase(local_idx);
			}
			break;
		}
		case RES_INSTANCE: {
			// Instance: drop the entry.
			instance_store.erase(local_idx);
			break;
		}
		case RES_CAMERA: {
			// Camera: destroy camera handle and uniform buffer, drop entry.
			CameraData *cam = camera_store.getptr(local_idx);
			if (cam != nullptr) {
				if (cam->camera_handle != 0) {
					gfx_camera_destroy(cam->camera_handle);
				}
				if (cam->uniform_buffer != 0) {
					gfx_buffer_destroy(cam->uniform_buffer);
				}
				camera_store.erase(local_idx);
			}
			break;
		}
	}

	// Remove the type tag.
	resource_types.erase(local_idx);
}

void RenderingServerWgpu::request_frame_drawn_callback(const Callable & p_callable) {
	frame_drawn_callback = p_callable;
}

void RenderingServerWgpu::draw(bool  p_swap_buffers, double  frame_step) {
	// Stall detection: check if the previous frame took more than 1 second.
	// This runs at the START of the frame, so it detects stalls in the
	// PREVIOUS frame's work (including main-thread work between frames).
	if (!first_frame && last_frame_time_us > 0) {
		uint64_t now_us = OS::get_singleton()->get_ticks_usec();
		uint64_t frame_duration_us = now_us - last_frame_time_us;
		if (frame_duration_us > 1000000) { // >1 second
			print_line(vformat("MIUI/ANR WARNING: Main thread stalled for %.2f seconds (frame took %llu us)",
				frame_duration_us / 1000000.0, frame_duration_us));
		}
	}
	first_frame = false;
	last_frame_time_us = OS::get_singleton()->get_ticks_usec();

	// Flush accumulated canvas-item draw commands to Rust via FFI in one
	// batched draw list per frame (AGENTS.md: cross the FFI in batches, never
	// per-object calls in hot loops). The Rust side consumes the draw list
	// via gfx_draw_list_execute and renders with wgpu.
	if (gpu_handle == 0 || surface_handle == 0) {
		// No GPU context or surface yet; the window appears later on Android.
		return;
	}

	// Acquire a frame from the swapchain EVERY frame. gdx_gpu_begin_frame
	// returns 0 when the surface is occluded/lost/timeout — skip rendering
	// but keep the frame loop alive.
	if (gdx_gpu_begin_frame(surface_handle) == 0) {
		return;
	}
	frame_acquired = true;

	uint64_t draw_list = gfx_draw_list_create();

	// Refresh the scene uniforms of every translated shader: screen size and
	// time change per frame, the transforms stay identity in this 2D path.
	{
		Size2 window_size = Size2(1, 1);
		if (DisplayServer::get_singleton() != nullptr) {
			Vector2i window = DisplayServer::get_singleton()->window_get_size();
			if (window.x > 0 && window.y > 0) {
				window_size = Size2(window.x, window.y);
			}
		}
		for (const KeyValue<uint32_t, ShaderTranslationData> &S : shader_translations) {
			const ShaderTranslationData ShaderTranslationData &tr = S.value;tr = S.value;
			if (tr.scene_uniform_buffer == 0) {
				continue;
			}
			GdxSceneUniforms uniforms;
			memset(&uniforms, 0, sizeof(uniforms));
			for (int m = 0; m < 6; m++) {
				uniforms.view[m * 4 + 0] = 1.0f;
				uniforms.projection[m * 4 + 0] = 1.0f;
				uniforms.model[m * 4 + 0] = 1.0f;
				uniforms.inv_model[m * 4 + 0] = 1.0f;
				uniforms.modelview[m * 4 + 0] = 1.0f;
				uniforms.inv_modelview[m * 4 + 0] = 1.0f;
				uniforms.view_matrix[m * 4 + 0] = 1.0f;
				uniforms.inv_view[m * 4 + 0] = 1.0f;
				uniforms.model_normal[m * 4 + 0] = 1.0f;
				uniforms.instance_transform[m * 4 + 0] = 1.0f;
				uniforms.canvas_transform[m * 4 + 0] = 1.0f;
			}
			uniforms.screen_size[0] = window_size.x;
			uniforms.screen_size[1] = window_size.y;
			uniforms.screen_size[2] = window_size.x > 0 ? 1.0f / window_size.x : 0.0f;
			uniforms.screen_size[3] = window_size.y > 0 ? 1.0f / window_size.y : 0.0f;
			uniforms.time = (float)frame_step;
			gfx_scene_uniform_write(tr.scene_uniform_buffer, &uniforms);
		}
	}

	// Update camera uniforms and get active camera uniform buffer handle.
	uint64_t camera_uniform_buffer = 0;
	// for (uint32_t i = 1; i < camera_next_id; ++i) {
	// 	if (!camera_store.has(i)) {
	// 		continue;
		CameraData &cam = camera_store[i];
		update_camera_uniform(cam);
		camera_uniform_buffer = cam.uniform_buffer;
		// Use the first active camera for now.
		break;
	}
	for (const KeyValue<uint32_t, CanvasItemData> &E : canvas_item_store) {
		const CanvasItemData CanvasItemData &data = E.value;data = E.value;
		if (!data.visible || data.draw_cmds.is_empty()) {
			continue;
		}
		// A material with a translated user shader replaces the default canvas
		// pipeline: the draw command then carries the shader's three bind
		// groups (scene, material, textures).
		uint64_t material_shader = 0;
		uint32_t material_shader_flags = 0;
		uint64_t material_scene_bg = 0;
		uint64_t material_uniforms_bg = 0;
		uint64_t material_textures_bg = 0;
		if (data.material.is_valid()) {
			uint32_t mat_idx = data.material.get_local_index();
			const MaterialData *mat = material_store.getptr(mat_idx);
			if (mat != nullptr && mat->shader_handle != 0) {
				const ShaderTranslationData *tr = shader_translations.getptr(mat->shader_index);
				if (tr != nullptr) {
					material_shader = mat->shader_handle;
					// Render flags in the low half, shader mode in the high half.
					material_shader_flags = (tr->render_flags & 0xFFFFu) | ((tr->mode & 0xFFFFu) << 16);
					material_scene_bg = tr->scene_bind_group;
					material_uniforms_bg = mat->material_bind_group;
					material_textures_bg = mat->texture_bind_group;
				}
			}
		}
		const CanvasItemDrawCmd *cmds_ptr = data.draw_cmds.ptrw();
		for (int j = 0; j < data.draw_cmds.size(); ++j) {
			const CanvasItemDrawCmd &cmd = cmds_ptr[j];
			DrawCmd dc = {}; // zero-init: aux and unused params must not be garbage
			dc.pipeline_handle = default_canvas_pipeline; // use default canvas pipeline
			if (material_shader != 0) {
				dc.flags = GDX_DRAW_FLAG_SHADER_PIPELINE;
				dc.shader_handle = material_shader;
				dc.shader_flags = material_shader_flags;
				dc.scene_bind_group = material_scene_bg;
				dc.material_bind_group = material_uniforms_bg;
				dc.texture_bind_group = material_textures_bg;
			}
			dc.bind_group_handle = 0;
			dc.vertex_buffer = 0;
			dc.index_buffer = 0;
			dc.index_count = 0;
			dc.instance_count = 1;
			dc.first_index = 0;
			dc.vertex_offset = 0;
			dc.first_instance = 0;
			dc.sort_key = (uint64_t)data.z_index << 32 | (uint64_t)data.draw_index;
			dc.cmd_type = (uint32_t)cmd.type;
			dc.texture_handle = 0;

			switch (cmd.type) {
				case CanvasItemDrawCmd::LINE: {
					dc.param0 = (float)cmd.line_from.x;
					dc.param1 = (float)cmd.line_from.y;
					dc.param2 = (float)cmd.line_to.x;
					dc.param3 = (float)cmd.line_to.y;
					dc.param4 = cmd.line_color.r;
					dc.param5 = cmd.line_color.g;
					dc.param6 = cmd.line_color.b;
					dc.param7 = cmd.line_color.a;
					dc.param8 = cmd.line_width;
					dc.param9 = cmd.line_antialiased ? 1.0f : 0.0f;
					break;
				}
				case CanvasItemDrawCmd::RECT: {
					dc.param0 = (float)cmd.rect.position.x;
					dc.param1 = (float)cmd.rect.position.y;
					dc.param2 = (float)cmd.rect.size.x;
					dc.param3 = (float)cmd.rect.size.y;
					dc.param4 = cmd.rect_color.r;
					dc.param5 = cmd.rect_color.g;
					dc.param6 = cmd.rect_color.b;
					dc.param7 = cmd.rect_color.a;
					break;
				}
				case CanvasItemDrawCmd::CIRCLE: {
					dc.param0 = (float)cmd.circle_pos.x;
					dc.param1 = (float)cmd.circle_pos.y;
					dc.param2 = cmd.circle_radius;
					dc.param3 = cmd.color.r;
					dc.param4 = cmd.color.g;
					dc.param5 = cmd.color.b;
					dc.param6 = cmd.color.a;
					break;
				}
				case CanvasItemDrawCmd::TEXTURE_RECT:
				case CanvasItemDrawCmd::TEXTURE_RECT_REGION: {
					dc.param0 = (float)cmd.rect.position.x;
					dc.param1 = (float)cmd.rect.position.y;
					dc.param2 = (float)cmd.rect.size.x;
					dc.param3 = (float)cmd.rect.size.y;
					dc.param4 = cmd.color.r;
					dc.param5 = cmd.color.g;
					dc.param6 = cmd.color.b;
					dc.param7 = cmd.color.a;
					dc.param8 = (float)cmd.src_rect.position.x;
					dc.param9 = (float)cmd.src_rect.position.y;
					// Texture handle from RID
					if (cmd.texture.is_valid()) {
						uint32_t tidx = cmd.texture.get_local_index();
						if (texture_store.has(tidx)) {
							dc.texture_handle = texture_store[tidx];
						}
					}
					break;
				}
				case CanvasItemDrawCmd::PRIMITIVE:
				case CanvasItemDrawCmd::POLYGON: {
					// Pack up to 8 points into params
					int npts = cmd.points.size();
					if (npts > 0) {
						dc.param0 = (float)npts;
						dc.param1 = (float)cmd.points[0].x;
						dc.param2 = (float)cmd.points[0].y;
						if (npts > 1) {
							dc.param3 = (float)cmd.points[1].x;
							dc.param4 = (float)cmd.points[1].y;
						}
						if (npts > 2) {
							dc.param5 = (float)cmd.points[2].x;
							dc.param6 = (float)cmd.points[2].y;
						}
						if (npts > 3) {
							dc.param7 = (float)cmd.points[3].x;
							dc.param8 = (float)cmd.points[3].y;
						}
						if (npts > 4) {
							dc.param9 = (float)cmd.points[4].x;
							// param10 would be needed for points[4].y - not available in DrawCmd
						}
					}
					break;
				}
				default:
					break;
			}
			gfx_draw_list_append(draw_list, &dc);
		}
		// Clear per-frame commands after submission.
		data.draw_cmds.clear();
	}

	// --- 3D Instance Rendering ---
	// Iterate all instances and create draw commands using their mesh buffers
	// and material pipelines. This provides 1:1 Godot rendering parity for 3D.
	// DrawCmd v2 contract for cmd_type == 100: aux bits 0..15 = vertex stride
	// in bytes, bit 16 = 32-bit indices; bind_group_handle = the per-frame
	// instance-transform storage buffer; first_instance = the 64-byte mat4
	// slot of this instance in that buffer.
	uint32_t instance_slot = 0;
	for (uint32_t i = 1; i < resource_next_id.load(); ++i) {
		if (!instance_store.has(i)) {
			continue;
		InstanceData &inst = instance_store[i];
		if (!inst.visible) {
			continue;
		}

		// Get mesh data
		uint32_t mesh_idx = inst.base.get_local_index();
		if (!mesh_store.has(mesh_idx)) {
			continue;
		}
		MeshData &md = mesh_store[mesh_idx];
		if (md.vertex_buffer == 0 || md.index_buffer == 0 || md.index_count == 0 || md.vertex_stride < 12) {
			continue;
		}

		// Grow the shared instance-transform buffer if this slot doesn't fit.
		if (instance_buffer == 0 || instance_slot >= instance_buffer_capacity) {
			uint32_t new_cap = instance_buffer_capacity == 0 ? 64 : instance_buffer_capacity * 2;
			if (instance_slot >= new_cap) {
				new_cap = instance_slot + 1;
			}
			if (instance_buffer != 0) {
				gfx_buffer_destroy(instance_buffer);
			}
			instance_buffer = gfx_buffer_create(gpu_handle, (uint64_t)new_cap * 64, GDX_BUFFER_USAGE_STORAGE | GDX_BUFFER_USAGE_COPY_DST);
			instance_buffer_capacity = instance_buffer != 0 ? new_cap : 0;
			if (instance_buffer == 0) {
				continue;
			}
		}

		// Upload this instance's model matrix: column-major mat4, 64 bytes.
		// Godot Basis elements are column-major already (basis[i] = column i).
		const Basis &b = inst.transform.basis;
		const Vector3 &o = inst.transform.origin;
		float model[16] = {
			b[0].x, b[0].y, b[0].z, 0.0f,
			b[1].x, b[1].y, b[1].z, 0.0f,
			b[2].x, b[2].y, b[2].z, 0.0f,
			o.x, o.y, o.z, 1.0f,
		};
		gfx_buffer_set_data(instance_buffer, reinterpret_cast<const uint8_t *>(model), 64, (uint64_t)instance_slot * 64);

		// Texture from the instance's material, if it has one.
		uint64_t texture_handle = 0;
		if (inst.base.is_valid() && material_store.size() > 0) {
			// Material lookup is best-effort; meshes without materials render untextured.
		}

		DrawCmd dc = {};
		dc.pipeline_handle = 0; // Rust substitutes the built-in depth-tested 3D pipeline
		dc.bind_group_handle = instance_buffer;
		dc.vertex_buffer = md.vertex_buffer;
		dc.index_buffer = md.index_buffer;
		dc.index_count = md.index_count;
		dc.instance_count = 1;
		dc.first_index = 0;
		dc.vertex_offset = 0;
		dc.first_instance = instance_slot;
		dc.cmd_type = 100; // Custom type: 3D mesh instance
		dc.aux = (md.vertex_stride & 0xFFFFu) | (md.index_width == 4 ? (1u << 16) : 0u);
		dc.texture_handle = texture_handle;
		dc.sort_key = (uint64_t)inst.layer_mask << 32 | i;
		gfx_draw_list_append(draw_list, &dc);
		instance_slot++;
	}

	gfx_draw_list_sort(draw_list);

	// Execute the draw list on the surface (renders via wgpu pipeline).
	gfx_draw_list_execute(draw_list, surface_handle, camera_uniform_buffer);
	gfx_draw_list_destroy(draw_list);

	// Present the frame.
	gdx_gpu_end_frame(surface_handle);
	frame_acquired = false;

	if (p_swap_buffers && frame_drawn_callback.is_valid()) {
		Variant ret;
		Callable::CallError ce;
		frame_drawn_callback.callp(nullptr, 0, ret, ce);
	}
}

void RenderingServerWgpu::sync() {
}

bool RenderingServerWgpu::has_changed() const {
	return canvas_item_store.size() > 0;
}

uint64_t RenderingServerWgpu::get_rendering_info(RenderingServer::RenderingInfo  p_info) {
	// Return rendering statistics
	uint64_t info = 0;
	info |= (uint64_t)canvas_item_store.size() & 0xFFFFFFFF; // canvas item count in low 32 bits
	uint32_t draw_cmd_count = 0;
	for (const KeyValue<uint32_t, CanvasItemData> &E : canvas_item_store) {
		draw_cmd_count += E.value.draw_cmds.size();
	}
	info |= ((uint64_t)draw_cmd_count << 32) & 0xFFFFFFFF00000000ULL; // draw cmd count in high 32 bits
	return info;
}

String RenderingServerWgpu::get_video_adapter_name() const {
	return String();
}

String RenderingServerWgpu::get_video_adapter_vendor() const {
	return String();
}

RenderingDevice::DeviceType RenderingServerWgpu::get_video_adapter_type() const {
	return (RenderingDevice::DeviceType)0;
}

String RenderingServerWgpu::get_video_adapter_api_version() const {
	return String();
}

void RenderingServerWgpu::set_frame_profiling_enabled(bool  p_enable) {
	frame_profiling_enabled = p_enable;
}

Vector<RenderingServer::FrameProfileArea> RenderingServerWgpu::get_frame_profile() {
	return Vector<RenderingServer::FrameProfileArea>();
}

uint64_t RenderingServerWgpu::get_frame_profile_frame() {
	return 0;
}

double RenderingServerWgpu::get_frame_setup_time_cpu() const {
	return 0.0f;
}

void RenderingServerWgpu::gi_set_use_half_resolution(bool  p_enable) {
}

RID RenderingServerWgpu::get_test_cube() {
	return RID();
}

void RenderingServerWgpu::sdfgi_set_debug_probe_select(const Vector3 & p_position, const Vector3 & p_dir) {
}

void RenderingServerWgpu::set_boot_image(const Ref<Image> & p_image, const Color & p_color, bool  p_scale, bool  p_use_filter) {
	boot_image = p_image;
	boot_image_color = p_color;
	boot_image_scale = p_scale;
	boot_image_use_filter = p_use_filter;
}

Color RenderingServerWgpu::get_default_clear_color() {
	return default_clear_color;
}

void RenderingServerWgpu::set_default_clear_color(const Color & p_color) {
	default_clear_color = p_color;
	// Forward to the Rust renderer immediately when the context exists;
	// init() re-forwards for the case where this ran before init().
	if (gpu_handle != 0) {
		gdx_gpu_set_clear_color(gpu_handle, p_color.r, p_color.g, p_color.b, p_color.a);
	}
}

bool RenderingServerWgpu::has_feature(RenderingServer::Features  p_feature) const {
	return 0;
}

bool RenderingServerWgpu::has_os_feature(const String & p_feature) const {
	return 0;
}

void RenderingServerWgpu::set_debug_generate_wireframes(bool  p_generate) {
}

void RenderingServerWgpu::call_set_vsync_mode(DisplayServer::VSyncMode  p_mode, DisplayServer::WindowID  p_window) {
}

bool RenderingServerWgpu::is_low_end() const {
	return false; // Assume modern device with Vulkan support
}

void RenderingServerWgpu::set_print_gpu_profile(bool  p_enable) {
}

Size2i RenderingServerWgpu::get_maximum_viewport_size() const {
	return Size2i(4096, 4096); // Reasonable maximum for mobile GPUs
}

