//! Constants and FFI POD types shared with the C++ `RenderingDeviceWgpu`
//! driver (`godot/drivers/wgpu_rd/gdx_rd_ffi.h`). Values mirror Godot 4.1.4's
//! `servers/rendering/rendering_device.h` enums one-to-one so the C++ side can
//! pass its enum values straight through.

/// Reserved bind group index carrying the push-constant emulation buffer.
/// Godot renderers only use uniform set indices 0..=3 (see
/// `renderer_rd/*` shader sources); 7 stays free with
/// `max_bind_groups = 8`.
pub const PUSH_CONSTANT_GROUP: u32 = 7;
pub const MAX_BIND_GROUPS: u32 = 8;

/// Platform codes for [`crate::gdx_rd_init`].
pub const PLATFORM_HEADLESS: u32 = 0;
pub const PLATFORM_ANDROID: u32 = 1;

pub const fn max(a: usize, b: usize) -> usize {
    if a > b {
        a
    } else {
        b
    }
}

/// Texture usage bits, mirroring `RenderingDevice::TextureUsageBits`.
pub mod texture_usage {
    pub const SAMPLING: u32 = 1;
    pub const COLOR_ATTACHMENT: u32 = 2;
    pub const DEPTH_STENCIL_ATTACHMENT: u32 = 4;
    pub const STORAGE: u32 = 8;
    pub const STORAGE_ATOMIC: u32 = 16;
    pub const COPY_SRC: u32 = 32;
    pub const COPY_DST: u32 = 64;
    pub const INPUT_ATTACHMENT: u32 = 128;
}

/// Buffer usage bits, mirroring `RenderingDevice::BufferUsageBits`.
pub mod buffer_usage {
    pub const VERTEX: u32 = 1;
    pub const INDEX: u32 = 2;
    pub const UNIFORM: u32 = 4;
    pub const STORAGE: u32 = 8;
    pub const COPY_SRC: u32 = 16;
    pub const COPY_DST: u32 = 32;
    pub const INDIRECT: u32 = 64;
}

/// Storage buffer usage bits, mirroring `RenderingDevice::StorageBufferUsage`.
pub mod storage_buffer_usage {
    pub const DIRECT_WRITE: u32 = 1;
}

/// Texture types, mirroring `RenderingDevice::TextureType`.
pub const TEXTURE_1D: u32 = 0;
pub const TEXTURE_2D: u32 = 1;
pub const TEXTURE_3D: u32 = 2;
pub const TEXTURE_CUBE: u32 = 3;
pub const TEXTURE_1D_ARRAY: u32 = 4;
pub const TEXTURE_2D_ARRAY: u32 = 5;
pub const TEXTURE_CUBE_ARRAY: u32 = 6;
pub const TEXTURE_MAX: u32 = 7;

/// Uniform types, mirroring `RenderingDevice::UniformType` (Godot 4.1.4).
pub const UNIFORM_TYPE_SAMPLER: u32 = 0;
/// Godot passes interleaved ids `[sampler, texture, ...]`; the C++ side
/// unwraps one pair per FFI row: `id` = texture, `id_aux` = sampler.
pub const UNIFORM_TYPE_SAMPLER_WITH_TEXTURE: u32 = 1;
pub const UNIFORM_TYPE_TEXTURE: u32 = 2;
pub const UNIFORM_TYPE_IMAGE: u32 = 3;
pub const UNIFORM_TYPE_TEXTURE_BUFFER: u32 = 4;
pub const UNIFORM_TYPE_SAMPLER_WITH_TEXTURE_BUFFER: u32 = 5;
pub const UNIFORM_TYPE_IMAGE_BUFFER: u32 = 6;
pub const UNIFORM_TYPE_UNIFORM_BUFFER: u32 = 7;
pub const UNIFORM_TYPE_STORAGE_BUFFER: u32 = 8;
pub const UNIFORM_TYPE_INPUT_ATTACHMENT: u32 = 9;
pub const UNIFORM_TYPE_MAX: u32 = 10;

/// Texture view swizzle components, mirroring `RenderingDevice::PipelineSpecializationConstant`
/// component naming (`TextureSwizzle`).
pub const TEXTURE_SWIZZLE_IDENTITY: u32 = 0;
pub const TEXTURE_SWIZZLE_ZERO: u32 = 1;
pub const TEXTURE_SWIZZLE_ONE: u32 = 2;
pub const TEXTURE_SWIZZLE_R: u32 = 3;
pub const TEXTURE_SWIZZLE_G: u32 = 4;
pub const TEXTURE_SWIZZLE_B: u32 = 5;
pub const TEXTURE_SWIZZLE_A: u32 = 6;

/// Shader stages, mirroring `RenderingDevice::ShaderStage`.
pub const SHADER_STAGE_VERTEX: u32 = 0;
pub const SHADER_STAGE_FRAGMENT: u32 = 1;
pub const SHADER_STAGE_TESSELATION_CONTROL: u32 = 2;
pub const SHADER_STAGE_TESSELATION_EVALUATION: u32 = 3;
pub const SHADER_STAGE_COMPUTE: u32 = 4;

/// Render primitives, mirroring `RenderingDevice::RenderPrimitive`.
pub const RENDER_PRIMITIVE_POINTS: u32 = 0;
pub const RENDER_PRIMITIVE_LINES: u32 = 1;
pub const RENDER_PRIMITIVE_LINES_WITH_ADJACENCY: u32 = 2;
pub const RENDER_PRIMITIVE_LINESTRIPS: u32 = 3;
pub const RENDER_PRIMITIVE_LINESTRIPS_WITH_ADJACENCY: u32 = 4;
pub const RENDER_PRIMITIVE_TRIANGLES: u32 = 5;
pub const RENDER_PRIMITIVE_TRIANGLES_WITH_ADJACENCY: u32 = 6;
pub const RENDER_PRIMITIVE_TRIANGLE_STRIPS: u32 = 7;
pub const RENDER_PRIMITIVE_TRIANGLE_STRIPS_WITH_AJACENCY: u32 = 8;
pub const RENDER_PRIMITIVE_TRIANGLE_STRIPS_WITH_RESTART_INDEX: u32 = 9;
pub const RENDER_PRIMITIVE_TESSELATION_PATCH: u32 = 10;
pub const RENDER_PRIMITIVE_MAX: u32 = 11;

/// Initial actions, mirroring `RenderingDevice::InitialAction`.
pub const INITIAL_ACTION_CLEAR: u32 = 0;
pub const INITIAL_ACTION_CLEAR_REGION: u32 = 1;
pub const INITIAL_ACTION_CLEAR_REGION_CONTINUE: u32 = 2;
pub const INITIAL_ACTION_KEEP: u32 = 3;
pub const INITIAL_ACTION_DROP: u32 = 4;
pub const INITIAL_ACTION_CONTINUE: u32 = 5;

/// Final actions, mirroring `RenderingDevice::FinalAction`.
pub const FINAL_ACTION_READ: u32 = 0;
pub const FINAL_ACTION_DISCARD: u32 = 1;
pub const FINAL_ACTION_CONTINUE: u32 = 2;

/// Compare operators, mirroring `RenderingDevice::CompareOperator`.
pub const COMPARE_OP_NEVER: u32 = 0;
pub const COMPARE_OP_LESS: u32 = 1;
pub const COMPARE_OP_EQUAL: u32 = 2;
pub const COMPARE_OP_LESS_OR_EQUAL: u32 = 3;
pub const COMPARE_OP_GREATER: u32 = 4;
pub const COMPARE_OP_NOT_EQUAL: u32 = 5;
pub const COMPARE_OP_GREATER_OR_EQUAL: u32 = 6;
pub const COMPARE_OP_ALWAYS: u32 = 7;

/// Stencil operations, mirroring `RenderingDevice::StencilOperation`.
pub const STENCILOP_KEEP: u32 = 0;
pub const STENCILOP_ZERO: u32 = 1;
pub const STENCILOP_REPLACE: u32 = 2;
pub const STENCILOP_INCREMENT_AND_CLAMP: u32 = 3;
pub const STENCILOP_DECREMENT_AND_CLAMP: u32 = 4;
pub const STENCILOP_INVERT: u32 = 5;
pub const STENCILOP_INCREMENT_AND_WRAP: u32 = 6;
pub const STENCILOP_DECREMENT_AND_WRAP: u32 = 7;

/// Blend factors, mirroring `RenderingDevice::BlendFactor`.
pub const BLEND_FACTOR_ZERO: u32 = 0;
pub const BLEND_FACTOR_ONE: u32 = 1;
pub const BLEND_FACTOR_SRC_COLOR: u32 = 2;
pub const BLEND_FACTOR_ONE_MINUS_SRC_COLOR: u32 = 3;
pub const BLEND_FACTOR_DST_COLOR: u32 = 4;
pub const BLEND_FACTOR_ONE_MINUS_DST_COLOR: u32 = 5;
pub const BLEND_FACTOR_SRC_ALPHA: u32 = 6;
pub const BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: u32 = 7;
pub const BLEND_FACTOR_DST_ALPHA: u32 = 8;
pub const BLEND_FACTOR_ONE_MINUS_DST_ALPHA: u32 = 9;
pub const BLEND_FACTOR_CONSTANT_COLOR: u32 = 10;
pub const BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR: u32 = 11;
pub const BLEND_FACTOR_CONSTANT_ALPHA: u32 = 12;
pub const BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA: u32 = 13;
pub const BLEND_FACTOR_SRC_ALPHA_SATURATE: u32 = 14;
pub const BLEND_FACTOR_SRC1_COLOR: u32 = 15;
pub const BLEND_FACTOR_ONE_MINUS_SRC1_COLOR: u32 = 16;
pub const BLEND_FACTOR_SRC1_ALPHA: u32 = 17;
pub const BLEND_FACTOR_ONE_MINUS_SRC1_ALPHA: u32 = 18;

/// Blend operations, mirroring `RenderingDevice::BlendOperation`.
pub const BLEND_OP_ADD: u32 = 0;
pub const BLEND_OP_SUBTRACT: u32 = 1;
pub const BLEND_OP_REVERSE_SUBTRACT: u32 = 2;
pub const BLEND_OP_MINIMUM: u32 = 3;
pub const BLEND_OP_MAXIMUM: u32 = 4;

/// Cull modes, mirroring `RenderingDevice::CullMode`.
pub const CULL_MODE_NONE: u32 = 0;
pub const CULL_MODE_FRONT: u32 = 1;
pub const CULL_MODE_BACK: u32 = 2;

/// Polygon winding, mirroring `RenderingDevice::PolygonCullMode` naming
/// (`FrontFaceState`). Godot uses `POLYGON_CULL_*` on the rasterization state.
pub const POLYGON_FRONT_FACE_CLOCKWISE: u32 = 0;
pub const POLYGON_FRONT_FACE_COUNTER_CLOCKWISE: u32 = 1;

/// Pipeline dynamic state flags, mirroring `RenderingDevice::PipelineDynamicStateFlags`.
pub const DYNAMIC_STATE_LINE_WIDTH: u32 = 1;

/// Sampler repeat modes, mirroring `RenderingDevice::SamplerRepeatMode`.
pub const SAMPLER_REPEAT_MODE_REPEAT: u32 = 0;
pub const SAMPLER_REPEAT_MODE_MIRRORED_REPEAT: u32 = 1;
pub const SAMPLER_REPEAT_MODE_CLAMP_TO_EDGE: u32 = 2;
pub const SAMPLER_REPEAT_MODE_CLAMP_TO_BORDER: u32 = 3;

/// Sampler filters, mirroring `RenderingDevice::SamplerFilter`.
pub const SAMPLER_FILTER_NEAREST: u32 = 0;
pub const SAMPLER_FILTER_LINEAR: u32 = 1;

/// Texture sample counts, mirroring `RenderingDevice::TextureSamples`.
pub const TEXTURE_SAMPLES_1: u32 = 0;
pub const TEXTURE_SAMPLES_2: u32 = 1;
pub const TEXTURE_SAMPLES_4: u32 = 2;
pub const TEXTURE_SAMPLES_8: u32 = 3;
pub const TEXTURE_SAMPLES_16: u32 = 4;
pub const TEXTURE_SAMPLES_MAX: u32 = 5;

/// Features, mirroring `RenderingDevice::Features`.
pub const SUPPORTS_MULTIVIEW: u32 = 0;
pub const SUPPORTS_FSR_HALF_FLOAT: u32 = 1;
pub const SUPPORTS_ATTACHMENT_VRS: u32 = 2;
pub const SUPPORTS_METADATA_TEXTURES: u32 = 3;

/// Resource kinds for `gdx_rd_free`.
pub const RESOURCE_TEXTURE: u32 = 0;
pub const RESOURCE_SAMPLER: u32 = 1;
pub const RESOURCE_BUFFER: u32 = 2;
pub const RESOURCE_SHADER: u32 = 3;
pub const RESOURCE_UNIFORM_SET: u32 = 4;
pub const RESOURCE_RENDER_PIPELINE: u32 = 5;
pub const RESOURCE_COMPUTE_PIPELINE: u32 = 6;
pub const RESOURCE_FRAMEBUFFER: u32 = 7;
pub const RESOURCE_VERTEX_ARRAY: u32 = 8;
pub const RESOURCE_INDEX_ARRAY: u32 = 9;

/// Texture slice types, mirroring `RenderingDevice::TextureSliceType`.
pub const TEXTURE_SLICE_2D: u32 = 0;
pub const TEXTURE_SLICE_CUBEMAP: u32 = 1;
pub const TEXTURE_SLICE_3D: u32 = 2;
pub const TEXTURE_SLICE_2D_ARRAY: u32 = 3;

/// Limits, mirroring `RenderingDevice::Limit` (exact enum order).
pub const LIMIT_MAX_BOUND_UNIFORM_SETS: u32 = 0;
pub const LIMIT_MAX_FRAMEBUFFER_COLOR_ATTACHMENTS: u32 = 1;
pub const LIMIT_MAX_TEXTURES_PER_UNIFORM_SET: u32 = 2;
pub const LIMIT_MAX_SAMPLERS_PER_UNIFORM_SET: u32 = 3;
pub const LIMIT_MAX_STORAGE_BUFFERS_PER_UNIFORM_SET: u32 = 4;
pub const LIMIT_MAX_STORAGE_IMAGES_PER_UNIFORM_SET: u32 = 5;
pub const LIMIT_MAX_UNIFORM_BUFFERS_PER_UNIFORM_SET: u32 = 6;
pub const LIMIT_MAX_DRAW_INDEXED_INDEX: u32 = 7;
pub const LIMIT_MAX_FRAMEBUFFER_HEIGHT: u32 = 8;
pub const LIMIT_MAX_FRAMEBUFFER_WIDTH: u32 = 9;
pub const LIMIT_MAX_TEXTURE_ARRAY_LAYERS: u32 = 10;
pub const LIMIT_MAX_TEXTURE_SIZE_1D: u32 = 11;
pub const LIMIT_MAX_TEXTURE_SIZE_2D: u32 = 12;
pub const LIMIT_MAX_TEXTURE_SIZE_3D: u32 = 13;
pub const LIMIT_MAX_TEXTURE_SIZE_CUBE: u32 = 14;
pub const LIMIT_MAX_TEXTURES_PER_SHADER_STAGE: u32 = 15;
pub const LIMIT_MAX_SAMPLERS_PER_SHADER_STAGE: u32 = 16;
pub const LIMIT_MAX_STORAGE_BUFFERS_PER_SHADER_STAGE: u32 = 17;
pub const LIMIT_MAX_STORAGE_IMAGES_PER_SHADER_STAGE: u32 = 18;
pub const LIMIT_MAX_UNIFORM_BUFFERS_PER_SHADER_STAGE: u32 = 19;
pub const LIMIT_MAX_PUSH_CONSTANT_SIZE: u32 = 20;
pub const LIMIT_MAX_UNIFORM_BUFFER_SIZE: u32 = 21;
pub const LIMIT_MAX_VERTEX_INPUT_ATTRIBUTE_OFFSET: u32 = 22;
pub const LIMIT_MAX_VERTEX_INPUT_ATTRIBUTES: u32 = 23;
pub const LIMIT_MAX_VERTEX_INPUT_BINDINGS: u32 = 24;
pub const LIMIT_MAX_VERTEX_INPUT_BINDING_STRIDE: u32 = 25;
pub const LIMIT_MIN_UNIFORM_BUFFER_OFFSET_ALIGNMENT: u32 = 26;
pub const LIMIT_MAX_COMPUTE_SHARED_MEMORY_SIZE: u32 = 27;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_X: u32 = 28;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_Y: u32 = 29;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_COUNT_Z: u32 = 30;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_INVOCATIONS: u32 = 31;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_X: u32 = 32;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_Y: u32 = 33;
pub const LIMIT_MAX_COMPUTE_WORKGROUP_SIZE_Z: u32 = 34;
pub const LIMIT_MAX_VIEWPORT_DIMENSIONS_X: u32 = 35;
pub const LIMIT_MAX_VIEWPORT_DIMENSIONS_Y: u32 = 36;
pub const LIMIT_SUBGROUP_SIZE: u32 = 37;
pub const LIMIT_SUBGROUP_IN_SHADERS: u32 = 38;
pub const LIMIT_SUBGROUP_OPERATIONS: u32 = 39;
pub const LIMIT_VRS_TEXEL_WIDTH: u32 = 40;
pub const LIMIT_VRS_TEXEL_HEIGHT: u32 = 41;

/// Memory usage kinds, mirroring `RenderingDevice::MemoryType`.
pub const MEMORY_TEXTURES: u32 = 0;
pub const MEMORY_BUFFERS: u32 = 1;
pub const MEMORY_TOTAL: u32 = 2;

/// Device type, mirroring `RenderingDevice::DeviceType`.
pub const DEVICE_TYPE_OTHER: u32 = 0;
pub const DEVICE_TYPE_INTEGRATED_GPU: u32 = 1;
pub const DEVICE_TYPE_DISCRETE_GPU: u32 = 2;
pub const DEVICE_TYPE_VIRTUAL_GPU: u32 = 3;
pub const DEVICE_TYPE_CPU: u32 = 4;

/// FFI POD: texture creation descriptor, mirroring `RenderingDevice::TextureFormat`
/// plus the explicit `TextureView`-independent bits.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiTextureFormat {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub mipmaps: u32,
    pub format: u32,
    pub texture_type: u32,
    pub samples: u32,
    pub usage_bits: u32,
}

/// FFI POD: texture view descriptor, mirroring `RenderingDevice::TextureView`.
/// `format` 0xFFFFFFFF means "same as parent". Non-identity swizzles are
/// rejected (wgpu has no component swizzle).
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiTextureView {
    pub format: u32,
    pub swizzle_r: u32,
    pub swizzle_g: u32,
    pub swizzle_b: u32,
    pub swizzle_a: u32,
    /// Base layer / mip for shared views created via
    /// `texture_create_shared_from_slice`; 0 for `texture_create_shared`.
    pub base_layer: u32,
    pub base_mip: u32,
    pub layers: u32,
    pub mipmaps: u32,
}

impl Default for FfiTextureView {
    fn default() -> Self {
        FfiTextureView {
            format: 0xFFFF_FFFF,
            swizzle_r: TEXTURE_SWIZZLE_R,
            swizzle_g: TEXTURE_SWIZZLE_G,
            swizzle_b: TEXTURE_SWIZZLE_B,
            swizzle_a: TEXTURE_SWIZZLE_A,
            base_layer: 0,
            base_mip: 0,
            layers: 0,
            mipmaps: 0,
        }
    }
}

/// FFI POD: sampler descriptor, mirroring `RenderingDevice::SamplerState`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiSamplerState {
    pub min_filter: u32,
    pub mag_filter: u32,
    pub mipmap_filter: u32,
    pub repeat_u: u32,
    pub repeat_v: u32,
    pub repeat_w: u32,
    pub compare_op: u32,
    pub lod_min: f32,
    pub lod_max: f32,
}

/// FFI POD: one entry of a uniform set, mirroring `RenderingDevice::Uniform`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiUniformEntry {
    pub uniform_type: u32,
    pub binding: u32,
    /// Resource id (texture/buffer/sampler or pair encoded by the C++ side
    /// for SAMPLER_WITH_TEXTURE: texture in `id`, sampler in `id_aux`).
    pub id: u64,
    pub id_aux: u64,
    /// Array size for `UNIFORM_TYPE_*` array uniforms; 1 for scalars.
    pub array_size: u32,
}

/// FFI POD: vertex attribute, mirroring `RenderingDevice::VertexAttribute`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiVertexAttribute {
    pub location: u32,
    pub offset: u32,
    pub format: u32,
    pub stride: u32,
}

/// FFI POD: one stage of a SPIR-V shader (pointer into C++ memory).
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiStageSpirv {
    pub stage: u32,
    pub data: *const u8,
    pub size: usize,
}

/// FFI POD: attachment format, mirroring `RenderingDevice::AttachmentFormat`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiAttachmentFormat {
    pub format: u32,
    pub samples: u32,
    pub usage_flags: u32,
}

/// FFI POD: specialization constant, mirroring
/// `RenderingDevice::PipelineSpecializationConstant`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiSpecConstant {
    pub value_u32: u32,
    pub type_bits: u32,
    pub constant_id: u32,
    pub is_bool: u32,
    pub is_float: u32,
}

/// FFI POD: full render pipeline state, mirroring the six pipeline state
/// structs of `RenderingDevice::render_pipeline_create`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiRenderPipelineDesc {
    pub shader_id: u64,
    pub framebuffer_format: u64,
    pub vertex_format: u64,
    pub render_primitive: u32,
    // PipelineRasterizationState
    pub line_width: f32,
    pub polygon_cull_mode: u32,
    pub front_face: u32,
    pub depth_bias_mode: u32,
    pub depth_bias_constant: f32,
    pub depth_bias_slope: f32,
    pub depth_bias_clamp: f32,
    // PipelineMultisampleState
    pub sample_count: u32,
    pub sample_mask: u32,
    pub enable_alpha_to_coverage: u32,
    // PipelineDepthStencilState
    pub enable_depth_test: u32,
    pub enable_depth_write: u32,
    pub depth_compare_operator: u32,
    pub enable_depth_range: u32,
    pub depth_range_min: f32,
    pub depth_range_max: f32,
    pub enable_stencil: u32,
    // Stencil: front then back (op fail, op pass, op depth_fail, compare)
    pub stencil_front: [u32; 4],
    pub stencil_back: [u32; 4],
    pub stencil_reference: u32,
    pub stencil_write_mask: u32,
    pub stencil_compare_mask: u32,
    // PipelineColorBlendState
    pub enable_logic_op: u32,
    pub logic_op: u32,
    pub blend_color: [f32; 4],
    pub attachment_count: u32,
    /// `attachment_count` * `FfiColorBlendAttachment` flattened after this
    /// struct in memory.
    pub attachments_offset: u32,
    pub dynamic_state_flags: u32,
}

/// FFI POD: per-attachment color blend state, mirroring
/// `RenderingDevice::PipelineColorBlendState::Attachment`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiColorBlendAttachment {
    pub enable_blend: u32,
    pub color_blend_op: u32,
    pub src_color_blend_factor: u32,
    pub dst_color_blend_factor: u32,
    pub alpha_blend_op: u32,
    pub src_alpha_blend_factor: u32,
    pub dst_alpha_blend_factor: u32,
    pub write_r: u32,
    pub write_g: u32,
    pub write_b: u32,
    pub write_a: u32,
}

impl Default for FfiColorBlendAttachment {
    fn default() -> Self {
        FfiColorBlendAttachment {
            enable_blend: 0,
            color_blend_op: BLEND_OP_ADD,
            src_color_blend_factor: BLEND_FACTOR_ONE,
            dst_color_blend_factor: BLEND_FACTOR_ZERO,
            alpha_blend_op: BLEND_OP_ADD,
            src_alpha_blend_factor: BLEND_FACTOR_ONE,
            dst_alpha_blend_factor: BLEND_FACTOR_ZERO,
            write_r: 1,
            write_g: 1,
            write_b: 1,
            write_a: 1,
        }
    }
}

/// FFI POD: draw list pass parameters, passed with the recorded command
/// stream to `gdx_rd_draw_list_execute`.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct FfiDrawListParams {
    /// Framebuffer to render into; 0 means the screen swapchain view.
    pub fb_id: u64,
    pub color_action: u32,
    pub color_final: u32,
    pub depth_initial: u32,
    pub depth_final: u32,
    /// Clear colors for up to `MAX_FRAMEBUFFER_COLOR_ATTACHMENTS` (8)
    /// color attachments, one `[r, g, b, a]` per slot.
    pub clear_colors: [[f32; 4]; 8],
    pub clear_depth: f32,
    pub clear_stencil: u32,
}
