#[derive(Debug, Clone, Copy)]
pub struct ShaderCaps {
    pub max_bind_groups: u32,
    pub max_uniform_buffer_binding_size: u32,
    pub max_storage_buffers_per_shader_stage: u32,
    pub max_samplers_per_shader_stage: u32,
    pub max_sampled_textures_per_shader_stage: u32,
    pub max_uniform_buffer_binding_size_alignment: u32,
    pub supports_float32_filterable: bool,
    pub supports_texture_storage: bool,
    pub supports_storage_buffer: bool,
    pub supports_multiview: bool,
    pub supports_primitive_index: bool,
    pub supports_f16: bool,
    pub supports_dual_source_blending: bool,
}

impl Default for ShaderCaps {
    fn default() -> Self {
        Self {
            max_bind_groups: 4,
            max_uniform_buffer_binding_size: 16384,
            max_storage_buffers_per_shader_stage: 4,
            max_samplers_per_shader_stage: 16,
            max_sampled_textures_per_shader_stage: 16,
            max_uniform_buffer_binding_size_alignment: 256,
            supports_float32_filterable: false,
            supports_texture_storage: false,
            supports_storage_buffer: true,
            supports_multiview: false,
            supports_primitive_index: false,
            supports_f16: false,
            supports_dual_source_blending: false,
        }
    }
}

impl ShaderCaps {
    pub fn naga_capabilities(&self) -> naga::valid::Capabilities {
        let mut caps = naga::valid::Capabilities::empty();
        if self.supports_f16 {
            caps |= naga::valid::Capabilities::SHADER_FLOAT16;
        }
        if self.supports_multiview {
            caps |= naga::valid::Capabilities::MULTIVIEW;
        }
        if self.supports_primitive_index {
            caps |= naga::valid::Capabilities::PRIMITIVE_INDEX;
        }
        if self.supports_dual_source_blending {
            caps |= naga::valid::Capabilities::DUAL_SOURCE_BLENDING;
        }
        caps
    }
}

pub const CAPS_FLAG_FLOAT32_FILTERABLE: u32 = 1 << 0;
pub const CAPS_FLAG_TEXTURE_STORAGE: u32 = 1 << 1;
pub const CAPS_FLAG_STORAGE_BUFFER: u32 = 1 << 2;
pub const CAPS_FLAG_MULTIVIEW: u32 = 1 << 3;
pub const CAPS_FLAG_PRIMITIVE_INDEX: u32 = 1 << 4;
pub const CAPS_FLAG_F16: u32 = 1 << 5;
pub const CAPS_FLAG_DUAL_SOURCE_BLENDING: u32 = 1 << 6;

pub fn caps_from_flags(flags: u32, max_bind_groups: u32, max_uniform_size: u32) -> ShaderCaps {
    ShaderCaps {
        max_bind_groups: max_bind_groups.max(1),
        max_uniform_buffer_binding_size: max_uniform_size.max(1024),
        supports_float32_filterable: flags & CAPS_FLAG_FLOAT32_FILTERABLE != 0,
        supports_texture_storage: flags & CAPS_FLAG_TEXTURE_STORAGE != 0,
        supports_storage_buffer: flags & CAPS_FLAG_STORAGE_BUFFER != 0,
        supports_multiview: flags & CAPS_FLAG_MULTIVIEW != 0,
        supports_primitive_index: flags & CAPS_FLAG_PRIMITIVE_INDEX != 0,
        supports_f16: flags & CAPS_FLAG_F16 != 0,
        supports_dual_source_blending: flags & CAPS_FLAG_DUAL_SOURCE_BLENDING != 0,
        ..Default::default()
    }
}
