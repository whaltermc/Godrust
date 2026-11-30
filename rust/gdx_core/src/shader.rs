//! Shader contract shared by the translator (`gdx_shader`) and the renderer
//! (`gdx_gpu`): bind group indices, render-mode flags, texture hint flags and
//! the layout of the per-frame scene uniform buffer.

/// Bind group holding the per-frame scene uniforms.
pub const GROUP_SCENE: u32 = 0;
/// Bind group holding the per-material uniform buffer.
pub const GROUP_MATERIAL: u32 = 1;
/// Bind group holding the material textures and their samplers.
pub const GROUP_TEXTURES: u32 = 2;

pub const RENDER_FLAG_BLEND_ADD: u32 = 1 << 0;
pub const RENDER_FLAG_BLEND_SUB: u32 = 1 << 1;
pub const RENDER_FLAG_BLEND_MUL: u32 = 1 << 2;
pub const RENDER_FLAG_BLEND_PREMUL_ALPHA: u32 = 1 << 3;
pub const RENDER_FLAG_BLEND_DISABLED: u32 = 1 << 4;
pub const RENDER_FLAG_BLEND_HL_MIX: u32 = 1 << 5;
pub const RENDER_FLAG_BLEND_HL_ADD: u32 = 1 << 6;
pub const RENDER_FLAG_BLEND_HL_SUB: u32 = 1 << 7;
pub const RENDER_FLAG_UNSHADED: u32 = 1 << 8;
pub const RENDER_FLAG_VERTEX_LIGHTING: u32 = 1 << 9;
pub const RENDER_FLAG_DEPTH_TEST_DISABLED: u32 = 1 << 10;
pub const RENDER_FLAG_DEPTH_DRAW_ALWAYS: u32 = 1 << 11;
pub const RENDER_FLAG_DEPTH_DRAW_NEVER: u32 = 1 << 12;
pub const RENDER_FLAG_CULL_FRONT: u32 = 1 << 13;
pub const RENDER_FLAG_CULL_DISABLED: u32 = 1 << 14;
pub const RENDER_FLAG_SKIP_VERTEX_TRANSFORM: u32 = 1 << 15;
pub const RENDER_FLAG_WORLD_VERTEX_COORDS: u32 = 1 << 16;
pub const RENDER_FLAG_WORLD_SPACE_COORDS: u32 = 1 << 17;
pub const RENDER_FLAG_SKIP_FRAGMENT_TRANSFORM: u32 = 1 << 18;
pub const RENDER_FLAG_SHADOWS_DISABLED: u32 = 1 << 19;
pub const RENDER_FLAG_DEPTH_DRAW_OPAQUE: u32 = 1 << 20;

pub const TEX_FLAG_FILTER_NEAREST: u32 = 1 << 0;
pub const TEX_FLAG_FILTER_LINEAR: u32 = 1 << 1;
pub const TEX_FLAG_FILTER_MIPMAP: u32 = 1 << 2;
pub const TEX_FLAG_FILTER_LINEAR_MIPMAP: u32 = 1 << 3;
pub const TEX_FLAG_FILTER_ANISOTROPIC: u32 = 1 << 4;
pub const TEX_FLAG_REPEAT_ENABLE: u32 = 1 << 5;
pub const TEX_FLAG_REPEAT_DISABLE: u32 = 1 << 6;
pub const TEX_FLAG_SOURCE_COLOR: u32 = 1 << 7;
pub const TEX_FLAG_SCREEN_TEXTURE: u32 = 1 << 8;
pub const TEX_FLAG_DEPTH_TEXTURE: u32 = 1 << 9;
pub const TEX_FLAG_NORMAL_ROUGHNESS_TEXTURE: u32 = 1 << 10;
pub const TEX_FLAG_TRANSMISSION_TEXTURE: u32 = 1 << 11;
pub const TEX_FLAG_REFRACTION_TEXTURE: u32 = 1 << 12;
pub const TEX_FLAG_CANVAS_TEXTURE: u32 = 1 << 13;
pub const TEX_FLAG_HDR: u32 = 1 << 14;

/// Per-frame scene uniforms. The layout matches the `SceneUniforms` struct
/// emitted by the shader translator (WGSL uniform address space rules).
#[repr(C)]
#[derive(Debug, Copy, Clone, Default)]
pub struct SceneUniforms {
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

const _: () = assert!(std::mem::size_of::<SceneUniforms>() == 768);
