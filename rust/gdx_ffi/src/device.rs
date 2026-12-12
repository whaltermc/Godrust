//! Resource management for the wgpu RenderingDevice: textures, buffers,
//! samplers, shaders, uniform sets, framebuffers, vertex/index arrays and
//! pipelines. Ids are allocated by the C++ side; Rust only stores and frees.

use std::collections::HashMap;
use std::sync::Arc;

use crate::consts::*;
use crate::formats;
use crate::shader::{BindingKind, ShaderReflection};

pub type Id = u64;

type BglSet = (
    Vec<Option<wgpu::BindGroupLayout>>,
    HashMap<(u32, u32), BindingKind>,
);

pub const FORMAT_ID_SAME: u32 = 0xFFFF_FFFF;

/// A texture slot: either an owned texture or a shared view of a parent
/// texture (`texture_create_shared*`). Shared views keep the parent's
/// `Arc` alive and carry their own default view.
#[derive(Clone)]
pub struct TextureSlot {
    pub texture: Arc<wgpu::Texture>,
    pub default_view: Option<wgpu::TextureView>,
    pub format: wgpu::TextureFormat,
    pub data_format: u32,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub layers: u32,
    pub mipmaps: u32,
    pub texture_type: u32,
}

impl TextureSlot {
    /// The full-size view used for attachments, copies and binds when the
    /// slot has no pre-made shared view.
    pub fn full_view(&self) -> wgpu::TextureView {
        if let Some(v) = &self.default_view {
            return v.clone();
        }
        let dimension = self.view_dimension();
        self.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(dimension),
            ..Default::default()
        })
    }

    pub fn view_dimension(&self) -> wgpu::TextureViewDimension {
        match self.texture_type {
            TEXTURE_1D | TEXTURE_1D_ARRAY => wgpu::TextureViewDimension::D1,
            TEXTURE_2D => {
                if self.layers > 1 {
                    wgpu::TextureViewDimension::D2Array
                } else {
                    wgpu::TextureViewDimension::D2
                }
            }
            TEXTURE_3D => wgpu::TextureViewDimension::D3,
            TEXTURE_CUBE => wgpu::TextureViewDimension::Cube,
            TEXTURE_2D_ARRAY => wgpu::TextureViewDimension::D2Array,
            TEXTURE_CUBE_ARRAY => wgpu::TextureViewDimension::CubeArray,
            _ => wgpu::TextureViewDimension::D2,
        }
    }
}

pub struct BufferEntry {
    pub buffer: wgpu::Buffer,
    pub size: u64,
    pub usage: u32,
}

pub struct ShaderEntry {
    /// One `wgpu::ShaderModule` per stage; naga renames every entry point to
    /// the same name, so stage WGSL must never be concatenated into one
    /// module.
    pub modules: Vec<(u32, wgpu::ShaderModule)>,
    pub reflection: ShaderReflection,
}

pub struct UniformSetEntry {
    pub entries: Vec<UniformResource>,
}

#[derive(Clone, Copy, Debug)]
pub struct UniformResource {
    pub kind: UniformResKind,
    pub binding: u32,
    pub id: Id,
    pub array_size: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UniformResKind {
    Texture,
    Sampler,
    Buffer { storage: bool },
    StorageTexture,
}

#[derive(Clone)]
pub struct FbFormatEntry {
    pub color_formats: Vec<wgpu::TextureFormat>,
    pub depth_format: Option<wgpu::TextureFormat>,
    pub samples: u32,
}

#[derive(Clone)]
pub struct FramebufferEntry {
    pub color_views: Vec<wgpu::TextureView>,
    pub depth_view: Option<wgpu::TextureView>,
    pub color_formats: Vec<wgpu::TextureFormat>,
    pub depth_format: Option<wgpu::TextureFormat>,
    pub samples: u32,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
}

#[derive(Clone)]
pub struct VertexFormatEntry {
    /// (array_stride, attributes) per vertex buffer, in binding order.
    pub layouts: Vec<(u64, Vec<wgpu::VertexAttribute>)>,
}

#[derive(Clone)]
pub struct VertexArrayEntry {
    pub bindings: Vec<(wgpu::Buffer, u64)>,
}

#[derive(Clone)]
pub struct IndexEntry {
    pub buffer: wgpu::Buffer,
    pub offset: u64,
    pub count: u32,
    pub format: wgpu::IndexFormat,
}

#[derive(Clone)]
pub struct RenderPipelineEntry {
    pub pipeline: wgpu::RenderPipeline,
    pub reflection: ShaderReflection,
    pub bind_layouts: Vec<Option<wgpu::BindGroupLayout>>,
    /// (array_stride, attributes) per vertex buffer, in binding order.
    pub vertex_layouts: Vec<(u64, Vec<wgpu::VertexAttribute>)>,
}

#[derive(Clone)]
pub struct ComputePipelineEntry {
    pub pipeline: wgpu::ComputePipeline,
    pub reflection: ShaderReflection,
    pub bind_layouts: Vec<Option<wgpu::BindGroupLayout>>,
}

pub struct ScreenState {
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub current: Option<wgpu::SurfaceTexture>,
    pub view: Option<wgpu::TextureView>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct BindCacheKey {
    pub pipeline: Id,
    pub group: u32,
    pub set: Id,
}

pub struct GpuDevice {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub limits: wgpu::Limits,

    pub textures: HashMap<Id, Arc<TextureSlot>>,
    pub buffers: HashMap<Id, Arc<BufferEntry>>,
    pub samplers: HashMap<Id, wgpu::Sampler>,
    pub shaders: HashMap<Id, Arc<ShaderEntry>>,
    pub uniform_sets: HashMap<Id, Arc<UniformSetEntry>>,
    pub fb_formats: HashMap<Id, Arc<FbFormatEntry>>,
    pub framebuffers: HashMap<Id, Arc<FramebufferEntry>>,
    pub vertex_formats: HashMap<Id, Arc<VertexFormatEntry>>,
    pub vertex_arrays: HashMap<Id, Arc<VertexArrayEntry>>,
    pub index_arrays: HashMap<Id, Arc<IndexEntry>>,
    pub render_pipelines: HashMap<Id, Arc<RenderPipelineEntry>>,
    pub compute_pipelines: HashMap<Id, Arc<ComputePipelineEntry>>,

    pub bind_cache: std::sync::Mutex<HashMap<BindCacheKey, wgpu::BindGroup>>,
    pub pending_staging: Vec<wgpu::Buffer>,

    pub screen: Option<ScreenState>,
    pub encoder: Option<wgpu::CommandEncoder>,
    pub screen_data_format: u32,
    pub memory_textures: u64,
    pub memory_buffers: u64,
    pub device_type: u32,
    pub device_name: String,
}

pub fn device_map_err(e: impl std::fmt::Display) -> u32 {
    crate::log(&format!("wgpu device error: {}", e));
    1
}

fn map_err(e: impl std::fmt::Display) -> u32 {
    device_map_err(e)
}

pub fn samples_to_wgpu(samples: u32) -> u32 {
    match samples {
        TEXTURE_SAMPLES_1 => 1,
        TEXTURE_SAMPLES_2 => 2,
        TEXTURE_SAMPLES_4 => 4,
        TEXTURE_SAMPLES_8 => 8,
        TEXTURE_SAMPLES_16 => 16,
        _ => 1,
    }
}

pub fn map_usage_texture(bits: u32) -> wgpu::TextureUsages {
    let mut u = wgpu::TextureUsages::empty();
    if bits & texture_usage::SAMPLING != 0 {
        u |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    if bits & texture_usage::COLOR_ATTACHMENT != 0 {
        u |= wgpu::TextureUsages::RENDER_ATTACHMENT;
    }
    if bits & texture_usage::DEPTH_STENCIL_ATTACHMENT != 0 {
        u |= wgpu::TextureUsages::RENDER_ATTACHMENT;
    }
    if bits & texture_usage::STORAGE != 0 {
        u |= wgpu::TextureUsages::STORAGE_BINDING;
    }
    if bits & (texture_usage::COPY_SRC | texture_usage::INPUT_ATTACHMENT) != 0 {
        u |= wgpu::TextureUsages::COPY_SRC;
    }
    if bits & texture_usage::COPY_DST != 0 {
        u |= wgpu::TextureUsages::COPY_DST;
    }
    if u.is_empty() {
        u = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    }
    u
}

pub fn map_usage_buffer(bits: u32) -> wgpu::BufferUsages {
    let mut u = wgpu::BufferUsages::empty();
    if bits & buffer_usage::VERTEX != 0 {
        u |= wgpu::BufferUsages::VERTEX;
    }
    if bits & buffer_usage::INDEX != 0 {
        u |= wgpu::BufferUsages::INDEX;
    }
    if bits & buffer_usage::UNIFORM != 0 {
        u |= wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
    }
    if bits & buffer_usage::STORAGE != 0 {
        u |= wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
    }
    if bits & buffer_usage::COPY_SRC != 0 {
        u |= wgpu::BufferUsages::COPY_SRC;
    }
    if bits & buffer_usage::COPY_DST != 0 {
        u |= wgpu::BufferUsages::COPY_DST;
    }
    if bits & buffer_usage::INDIRECT != 0 {
        u |= wgpu::BufferUsages::INDIRECT;
    }
    if u.is_empty() {
        u = wgpu::BufferUsages::COPY_DST;
    }
    u
}

fn map_texture_type(t: u32) -> wgpu::TextureDimension {
    match t {
        TEXTURE_1D | TEXTURE_1D_ARRAY => wgpu::TextureDimension::D1,
        TEXTURE_3D => wgpu::TextureDimension::D3,
        _ => wgpu::TextureDimension::D2,
    }
}

fn map_compare_op(op: u32) -> wgpu::CompareFunction {
    match op {
        COMPARE_OP_NEVER => wgpu::CompareFunction::Never,
        COMPARE_OP_LESS => wgpu::CompareFunction::Less,
        COMPARE_OP_EQUAL => wgpu::CompareFunction::Equal,
        COMPARE_OP_LESS_OR_EQUAL => wgpu::CompareFunction::LessEqual,
        COMPARE_OP_GREATER => wgpu::CompareFunction::Greater,
        COMPARE_OP_NOT_EQUAL => wgpu::CompareFunction::NotEqual,
        COMPARE_OP_GREATER_OR_EQUAL => wgpu::CompareFunction::GreaterEqual,
        _ => wgpu::CompareFunction::Always,
    }
}

pub fn map_stencil_op(op: u32) -> wgpu::StencilOperation {
    match op {
        STENCILOP_KEEP => wgpu::StencilOperation::Keep,
        STENCILOP_ZERO => wgpu::StencilOperation::Zero,
        STENCILOP_REPLACE => wgpu::StencilOperation::Replace,
        STENCILOP_INCREMENT_AND_CLAMP => wgpu::StencilOperation::IncrementClamp,
        STENCILOP_DECREMENT_AND_CLAMP => wgpu::StencilOperation::DecrementClamp,
        STENCILOP_INVERT => wgpu::StencilOperation::Invert,
        STENCILOP_INCREMENT_AND_WRAP => wgpu::StencilOperation::IncrementWrap,
        STENCILOP_DECREMENT_AND_WRAP => wgpu::StencilOperation::DecrementWrap,
        _ => wgpu::StencilOperation::Keep,
    }
}

fn map_repeat(mode: u32) -> wgpu::AddressMode {
    match mode {
        SAMPLER_REPEAT_MODE_MIRRORED_REPEAT => wgpu::AddressMode::MirrorRepeat,
        SAMPLER_REPEAT_MODE_CLAMP_TO_EDGE => wgpu::AddressMode::ClampToEdge,
        SAMPLER_REPEAT_MODE_CLAMP_TO_BORDER => wgpu::AddressMode::ClampToBorder,
        SAMPLER_REPEAT_MODE_REPEAT => wgpu::AddressMode::Repeat,
        _ => wgpu::AddressMode::ClampToEdge,
    }
}

fn map_filter(f: u32) -> wgpu::FilterMode {
    match f {
        SAMPLER_FILTER_NEAREST => wgpu::FilterMode::Nearest,
        _ => wgpu::FilterMode::Linear,
    }
}

fn map_blend_factor(f: u32) -> wgpu::BlendFactor {
    match f {
        BLEND_FACTOR_ZERO => wgpu::BlendFactor::Zero,
        BLEND_FACTOR_ONE => wgpu::BlendFactor::One,
        BLEND_FACTOR_SRC_COLOR => wgpu::BlendFactor::Src,
        BLEND_FACTOR_ONE_MINUS_SRC_COLOR => wgpu::BlendFactor::OneMinusSrc,
        BLEND_FACTOR_DST_COLOR => wgpu::BlendFactor::Dst,
        BLEND_FACTOR_ONE_MINUS_DST_COLOR => wgpu::BlendFactor::OneMinusDst,
        BLEND_FACTOR_SRC_ALPHA => wgpu::BlendFactor::SrcAlpha,
        BLEND_FACTOR_ONE_MINUS_SRC_ALPHA => wgpu::BlendFactor::OneMinusSrcAlpha,
        BLEND_FACTOR_DST_ALPHA => wgpu::BlendFactor::DstAlpha,
        BLEND_FACTOR_ONE_MINUS_DST_ALPHA => wgpu::BlendFactor::OneMinusDstAlpha,
        BLEND_FACTOR_CONSTANT_COLOR => wgpu::BlendFactor::Constant,
        BLEND_FACTOR_ONE_MINUS_CONSTANT_COLOR => wgpu::BlendFactor::OneMinusConstant,
        BLEND_FACTOR_CONSTANT_ALPHA => wgpu::BlendFactor::Constant,
        BLEND_FACTOR_ONE_MINUS_CONSTANT_ALPHA => wgpu::BlendFactor::OneMinusConstant,
        BLEND_FACTOR_SRC_ALPHA_SATURATE => wgpu::BlendFactor::SrcAlphaSaturated,
        _ => wgpu::BlendFactor::One,
    }
}

fn map_blend_op(op: u32) -> wgpu::BlendOperation {
    match op {
        BLEND_OP_SUBTRACT => wgpu::BlendOperation::Subtract,
        BLEND_OP_REVERSE_SUBTRACT => wgpu::BlendOperation::ReverseSubtract,
        BLEND_OP_MINIMUM => wgpu::BlendOperation::Min,
        BLEND_OP_MAXIMUM => wgpu::BlendOperation::Max,
        _ => wgpu::BlendOperation::Add,
    }
}

fn map_primitive(p: u32) -> Option<wgpu::PrimitiveTopology> {
    Some(match p {
        RENDER_PRIMITIVE_POINTS => wgpu::PrimitiveTopology::PointList,
        RENDER_PRIMITIVE_LINES | RENDER_PRIMITIVE_LINES_WITH_ADJACENCY => {
            wgpu::PrimitiveTopology::LineList
        }
        RENDER_PRIMITIVE_LINESTRIPS | RENDER_PRIMITIVE_LINESTRIPS_WITH_ADJACENCY => {
            wgpu::PrimitiveTopology::LineStrip
        }
        RENDER_PRIMITIVE_TRIANGLES | RENDER_PRIMITIVE_TRIANGLES_WITH_ADJACENCY => {
            wgpu::PrimitiveTopology::TriangleList
        }
        RENDER_PRIMITIVE_TRIANGLE_STRIPS
        | RENDER_PRIMITIVE_TRIANGLE_STRIPS_WITH_AJACENCY
        | RENDER_PRIMITIVE_TRIANGLE_STRIPS_WITH_RESTART_INDEX => {
            wgpu::PrimitiveTopology::TriangleStrip
        }
        _ => return None,
    })
}

impl GpuDevice {
    pub fn texture_view(&self, id: Id) -> Result<wgpu::TextureView, String> {
        let slot = self
            .textures
            .get(&id)
            .ok_or_else(|| format!("texture {} not found", id))?;
        Ok(slot.full_view())
    }

    pub fn texture_create(
        &mut self,
        id: Id,
        fmt: &crate::consts::FfiTextureFormat,
        data: &[u8],
    ) -> Result<(), u32> {
        let format = formats::data_format_to_wgpu(fmt.format)
            .ok_or_else(|| map_err(format!("unsupported data format {}", fmt.format)))?;
        let dimension = map_texture_type(fmt.texture_type);
        let samples = samples_to_wgpu(fmt.samples);
        if samples > 1 && !data.is_empty() {
            return Err(map_err("initial data on multisampled texture"));
        }
        let size = wgpu::Extent3d {
            width: fmt.width.max(1),
            height: fmt.height.max(1),
            depth_or_array_layers: if dimension == wgpu::TextureDimension::D3 {
                fmt.depth.max(1)
            } else {
                fmt.layers.max(1)
            },
        };
        let usage = map_usage_texture(fmt.usage_bits) | wgpu::TextureUsages::COPY_DST;
        let label = format!("tex {}", id);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(&label),
            size,
            mip_level_count: fmt.mipmaps.max(1),
            sample_count: samples,
            dimension,
            format,
            usage,
            view_formats: &[],
        });
        self.memory_textures += texture.size().width as u64
            * texture.size().height as u64
            * texture.size().depth_or_array_layers as u64
            * formats::format_bytes_per_block(fmt.format).unwrap_or(4) as u64;
        if !data.is_empty() {
            self.texture_upload(
                id,
                &texture,
                format,
                fmt,
                data,
                0,
                0,
                0,
                size.width,
                size.height,
                size.depth_or_array_layers,
                0,
                0,
            )?;
        }
        self.textures.insert(
            id,
            Arc::new(TextureSlot {
                texture: Arc::new(texture),
                default_view: None,
                format,
                data_format: fmt.format,
                width: fmt.width.max(1),
                height: fmt.height.max(1),
                depth: fmt.depth.max(1),
                layers: fmt.layers.max(1),
                mipmaps: fmt.mipmaps.max(1),
                texture_type: fmt.texture_type,
            }),
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn texture_upload(
        &mut self,
        id: Id,
        texture: &wgpu::Texture,
        _format: wgpu::TextureFormat,
        fmt: &crate::consts::FfiTextureFormat,
        data: &[u8],
        dst_x: u32,
        dst_y: u32,
        dst_z: u32,
        width: u32,
        height: u32,
        depth_layers: u32,
        mip: u32,
        _layer: u32,
    ) -> Result<(), u32> {
        let _ = id;
        let (bw, bh) = formats::format_block_dims(fmt.format);
        let bpb = formats::format_bytes_per_block(fmt.format)
            .ok_or_else(|| map_err("no bytes per block for upload"))?;
        let rows = height.div_ceil(bh);
        let tight_row_bytes = width.div_ceil(bw) * bpb;
        let expected = tight_row_bytes as u64 * rows as u64 * depth_layers as u64;
        if data.len() as u64 != expected {
            return Err(map_err(format!(
                "texture upload size mismatch: got {}, expected {}",
                data.len(),
                expected
            )));
        }
        let bytes_per_row = (tight_row_bytes + 255) & !255;
        if bytes_per_row as u64 > self.limits.max_texture_dimension_2d as u64 * 64 {
            return Err(map_err("texture upload row pitch exceeds limit"));
        }
        let aspect = if formats::is_depth_or_stencil(fmt.format) {
            wgpu::TextureAspect::DepthOnly
        } else {
            wgpu::TextureAspect::All
        };
        // `write_texture` strides the source by `bytes_per_row`; Godot hands
        // in tightly packed rows, so repack into the aligned pitch.
        let padded;
        let src: &[u8] = if bytes_per_row as usize != tight_row_bytes as usize {
            let tight = tight_row_bytes as usize;
            let aligned = bytes_per_row as usize;
            let mut buf = Vec::with_capacity(aligned * rows as usize * depth_layers as usize);
            for image in 0..depth_layers as usize {
                for row in 0..rows as usize {
                    let start = (image * rows as usize + row) * tight;
                    buf.extend_from_slice(&data[start..start + tight]);
                    buf.resize(buf.len() + (aligned - tight), 0);
                }
            }
            padded = buf;
            &padded
        } else {
            data
        };
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: mip,
                origin: wgpu::Origin3d {
                    x: dst_x,
                    y: dst_y,
                    z: dst_z,
                },
                aspect,
            },
            src,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: depth_layers,
            },
        );
        Ok(())
    }

    pub fn texture_create_shared(
        &mut self,
        id: Id,
        parent: Id,
        view: &crate::consts::FfiTextureView,
    ) -> Result<(), u32> {
        let slot = self
            .textures
            .get(&parent)
            .ok_or_else(|| map_err(format!("shared texture parent {} not found", parent)))?
            .as_ref()
            .clone();
        let format = if view.format != FORMAT_ID_SAME {
            formats::data_format_to_wgpu(view.format)
                .ok_or_else(|| map_err("bad shared view format"))?
        } else {
            slot.format
        };
        let data_format = if view.format != FORMAT_ID_SAME {
            view.format
        } else {
            slot.data_format
        };
        if view.swizzle_r != TEXTURE_SWIZZLE_R
            || view.swizzle_g != TEXTURE_SWIZZLE_G
            || view.swizzle_b != TEXTURE_SWIZZLE_B
            || view.swizzle_a != TEXTURE_SWIZZLE_A
        {
            crate::log("wgpu: non-identity swizzle ignored");
        }
        let layers = if view.layers == 0 {
            slot.layers
        } else {
            view.layers
        };
        let mips = if view.mipmaps == 0 {
            slot.mipmaps
        } else {
            view.mipmaps
        };
        let dimension = if slot.texture_type == TEXTURE_CUBE {
            wgpu::TextureViewDimension::Cube
        } else if slot.texture_type == TEXTURE_3D {
            wgpu::TextureViewDimension::D3
        } else if layers > 1 {
            wgpu::TextureViewDimension::D2Array
        } else {
            wgpu::TextureViewDimension::D2
        };
        let view_obj = slot.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            dimension: Some(dimension),
            base_mip_level: view.base_mip,
            mip_level_count: Some(mips),
            base_array_layer: view.base_layer,
            array_layer_count: Some(layers),
            ..Default::default()
        });
        self.textures.insert(
            id,
            Arc::new(TextureSlot {
                texture: slot.texture,
                default_view: Some(view_obj),
                format,
                data_format,
                width: slot.width,
                height: slot.height,
                depth: slot.depth,
                layers,
                mipmaps: mips,
                texture_type: slot.texture_type,
            }),
        );
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn texture_update(
        &mut self,
        id: Id,
        data: &[u8],
        x: u32,
        y: u32,
        z: u32,
        w: u32,
        h: u32,
        d: u32,
        mip: u32,
        layer: u32,
    ) -> Result<(), u32> {
        let slot = self
            .textures
            .get(&id)
            .ok_or_else(|| map_err(format!("texture {} not found", id)))?;
        let format = slot.format;
        let texture = slot.texture.clone();
        let fmt = crate::consts::FfiTextureFormat {
            width: slot.width,
            height: slot.height,
            depth: slot.depth,
            layers: slot.layers,
            mipmaps: slot.mipmaps,
            format: slot.data_format,
            texture_type: slot.texture_type,
            samples: TEXTURE_SAMPLES_1,
            usage_bits: 0,
        };
        self.texture_upload(
            id, &texture, format, &fmt, data, x, y, z, w, h, d, mip, layer,
        )
    }

    /// Size in bytes of one mip level of one layer, with 256-byte row
    /// alignment removed (this function returns the tightly-packed size; the
    /// copy itself handles alignment).
    pub fn texture_data_size(&self, id: Id, mip: u32) -> Result<u64, u32> {
        let slot = self
            .textures
            .get(&id)
            .ok_or_else(|| map_err("texture not found"))?;
        let (bw, bh) = formats::format_block_dims(slot.data_format);
        let bpb = formats::format_bytes_per_block(slot.data_format).unwrap_or(4);
        let mip_w = (slot.width >> mip).max(1);
        let mip_h = (slot.height >> mip).max(1);
        let mip_d = (slot.depth >> mip).max(1);
        let images = if slot.texture_type == crate::consts::TEXTURE_3D {
            mip_d
        } else {
            slot.layers.max(1)
        };
        let rows = mip_h.div_ceil(bh);
        let row_bytes = mip_w.div_ceil(bw) * bpb;
        Ok(row_bytes as u64 * rows as u64 * images as u64)
    }

    pub fn texture_get_data(
        &mut self,
        id: Id,
        mip: u32,
        layer: u32,
        out: &mut [u8],
    ) -> Result<(), u32> {
        let slot = self
            .textures
            .get(&id)
            .ok_or_else(|| map_err("texture not found"))?
            .as_ref()
            .clone();
        let (bw, bh) = formats::format_block_dims(slot.data_format);
        let bpb = formats::format_bytes_per_block(slot.data_format).unwrap_or(4);
        let mip_w = (slot.width >> mip).max(1);
        let mip_h = (slot.height >> mip).max(1);
        let row_bytes = mip_w.div_ceil(bw) * bpb;
        let aligned = (row_bytes + 255) & !255;
        let rows = mip_h.div_ceil(bh);
        let size = aligned as u64 * rows as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &slot.texture,
                mip_level: mip,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(aligned),
                    rows_per_image: Some(rows),
                },
            },
            wgpu::Extent3d {
                width: mip_w,
                height: mip_h,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        read_back(
            &self.device,
            &staging,
            out,
            row_bytes as usize,
            aligned as usize,
            rows as usize,
        )
    }

    pub fn buffer_create(
        &mut self,
        id: Id,
        size: u64,
        usage_bits: u32,
        data: &[u8],
    ) -> Result<(), u32> {
        let usage = map_usage_buffer(usage_bits);
        let label = format!("buf {}", id);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&label),
            size: size.max(4),
            usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        if !data.is_empty() {
            if data.len() as u64 > size {
                return Err(map_err("buffer init data larger than buffer"));
            }
            self.queue.write_buffer(&buffer, 0, data);
        }
        self.memory_buffers += size;
        self.buffers.insert(
            id,
            Arc::new(BufferEntry {
                buffer,
                size,
                usage: usage_bits,
            }),
        );
        Ok(())
    }

    pub fn buffer_update(&mut self, id: Id, data: &[u8], offset: u64) -> Result<(), u32> {
        let entry = self
            .buffers
            .get(&id)
            .ok_or_else(|| map_err(format!("buffer {} not found", id)))?;
        if offset + data.len() as u64 > entry.size {
            return Err(map_err("buffer update out of range"));
        }
        self.queue.write_buffer(&entry.buffer, offset, data);
        Ok(())
    }

    pub fn buffer_get_data(&mut self, id: Id, out: &mut [u8]) -> Result<(), u32> {
        let entry = self
            .buffers
            .get(&id)
            .ok_or_else(|| map_err("buffer not found"))?
            .as_ref()
            .clone();
        if out.len() as u64 > entry.size {
            return Err(map_err("buffer read larger than buffer"));
        }
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: out.len() as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        encoder.copy_buffer_to_buffer(&entry.buffer, 0, &staging, 0, out.len() as u64);
        self.queue.submit([encoder.finish()]);
        read_back(&self.device, &staging, out, out.len(), out.len(), 1)
    }

    pub fn sampler_create(
        &mut self,
        id: Id,
        st: &crate::consts::FfiSamplerState,
    ) -> Result<(), u32> {
        let lod_max = if st.lod_max >= st.lod_min {
            st.lod_max
        } else {
            st.lod_max.max(0.0)
        };
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: None,
            address_mode_u: map_repeat(st.repeat_u),
            address_mode_v: map_repeat(st.repeat_v),
            address_mode_w: map_repeat(st.repeat_w),
            mag_filter: map_filter(st.mag_filter),
            min_filter: map_filter(st.min_filter),
            mipmap_filter: match st.mipmap_filter {
                SAMPLER_FILTER_NEAREST => wgpu::MipmapFilterMode::Nearest,
                _ => wgpu::MipmapFilterMode::Linear,
            },
            lod_min_clamp: st.lod_min,
            lod_max_clamp: if st.lod_max < st.lod_min {
                32.0
            } else {
                lod_max.max(st.lod_min)
            },
            compare: if st.compare_op == COMPARE_OP_ALWAYS {
                None
            } else {
                Some(map_compare_op(st.compare_op))
            },
            anisotropy_clamp: 1,
            border_color: Some(wgpu::SamplerBorderColor::OpaqueBlack),
        });
        self.samplers.insert(id, sampler);
        Ok(())
    }

    pub fn uniform_set_create(
        &mut self,
        id: Id,
        entries: &[crate::consts::FfiUniformEntry],
    ) -> Result<(), u32> {
        let mut out = Vec::with_capacity(entries.len());
        for e in entries {
            match e.uniform_type {
                UNIFORM_TYPE_SAMPLER => out.push(UniformResource {
                    kind: UniformResKind::Sampler,
                    binding: e.binding,
                    id: e.id,
                    array_size: e.array_size.max(1),
                }),
                UNIFORM_TYPE_TEXTURE | UNIFORM_TYPE_INPUT_ATTACHMENT => out.push(UniformResource {
                    kind: UniformResKind::Texture,
                    binding: e.binding,
                    id: e.id,
                    array_size: e.array_size.max(1),
                }),
                UNIFORM_TYPE_SAMPLER_WITH_TEXTURE => {
                    // Godot 4.1 passes interleaved [sampler, texture] ids; the
                    // C++ side unwraps one pair per row (id = texture,
                    // id_aux = sampler). SPIR-V has them split at binding and
                    // binding + SAMPLER_BINDING_OFFSET.
                    out.push(UniformResource {
                        kind: UniformResKind::Texture,
                        binding: e.binding,
                        id: e.id,
                        array_size: e.array_size.max(1),
                    });
                    out.push(UniformResource {
                        kind: UniformResKind::Sampler,
                        binding: e.binding + crate::spirv_split::SAMPLER_BINDING_OFFSET,
                        id: e.id_aux,
                        array_size: e.array_size.max(1),
                    });
                }
                UNIFORM_TYPE_UNIFORM_BUFFER => out.push(UniformResource {
                    kind: UniformResKind::Buffer { storage: false },
                    binding: e.binding,
                    id: e.id,
                    array_size: 1,
                }),
                UNIFORM_TYPE_STORAGE_BUFFER => out.push(UniformResource {
                    kind: UniformResKind::Buffer { storage: true },
                    binding: e.binding,
                    id: e.id,
                    array_size: 1,
                }),
                UNIFORM_TYPE_IMAGE => out.push(UniformResource {
                    kind: UniformResKind::StorageTexture,
                    binding: e.binding,
                    id: e.id,
                    array_size: e.array_size.max(1),
                }),
                // Texel-buffer stubs: Godot texture/image buffers are created
                // as storage buffers on this backend (documented limitation).
                UNIFORM_TYPE_TEXTURE_BUFFER | UNIFORM_TYPE_IMAGE_BUFFER => {
                    out.push(UniformResource {
                        kind: UniformResKind::Buffer { storage: true },
                        binding: e.binding,
                        id: e.id,
                        array_size: 1,
                    })
                }
                other => {
                    return Err(map_err(format!("unsupported uniform type {}", other)));
                }
            }
        }
        self.uniform_sets
            .insert(id, Arc::new(UniformSetEntry { entries: out }));
        Ok(())
    }

    pub fn fb_format_create(
        &mut self,
        id: Id,
        attachments: &[crate::consts::FfiAttachmentFormat],
        depth_format: u32,
    ) -> Result<(), u32> {
        let mut color_formats = Vec::new();
        let mut samples = 1u32;
        for a in attachments {
            if a.usage_flags & texture_usage::COLOR_ATTACHMENT != 0 {
                let f = formats::data_format_to_wgpu(a.format)
                    .ok_or_else(|| map_err("bad attachment format"))?;
                color_formats.push(f);
                samples = samples_to_wgpu(a.samples);
            } else if a.usage_flags & texture_usage::DEPTH_STENCIL_ATTACHMENT != 0 {
                samples = samples_to_wgpu(a.samples);
            }
        }
        let depth = if depth_format != FORMAT_ID_SAME {
            Some(
                formats::data_format_to_wgpu(depth_format)
                    .ok_or_else(|| map_err("bad depth attachment format"))?,
            )
        } else {
            None
        };
        self.fb_formats.insert(
            id,
            Arc::new(FbFormatEntry {
                color_formats,
                depth_format: depth,
                samples,
            }),
        );
        Ok(())
    }

    pub fn framebuffer_create(
        &mut self,
        id: Id,
        format_id: Id,
        texture_ids: &[Id],
    ) -> Result<(), u32> {
        let fmt = self
            .fb_formats
            .get(&format_id)
            .ok_or_else(|| map_err("framebuffer format not found"))?
            .clone();
        let mut color_views = Vec::new();
        let mut depth_view = None;
        let mut width = 0u32;
        let mut height = 0u32;
        let mut layers = 1u32;
        for tid in texture_ids {
            let slot = self
                .textures
                .get(tid)
                .ok_or_else(|| map_err("framebuffer texture not found"))?
                .as_ref()
                .clone();
            if width == 0 {
                width = slot.width;
                height = slot.height;
                layers = slot.layers;
            }
            let view = slot.full_view();
            if formats::is_depth_or_stencil(slot.data_format) {
                depth_view = Some(view);
            } else {
                color_views.push(view);
            }
        }
        self.framebuffers.insert(
            id,
            Arc::new(FramebufferEntry {
                color_views,
                depth_view,
                color_formats: fmt.color_formats.clone(),
                depth_format: fmt.depth_format,
                samples: fmt.samples,
                width,
                height,
                layers,
            }),
        );
        Ok(())
    }

    pub fn vertex_format_create(
        &mut self,
        id: Id,
        attrs: &[crate::consts::FfiVertexAttribute],
    ) -> Result<(), u32> {
        let mut by_stride: Vec<(u32, Vec<wgpu::VertexAttribute>)> = Vec::new();
        for a in attrs {
            let vf = formats::data_format_to_vertex_format(a.format)
                .ok_or_else(|| map_err(format!("bad vertex attribute format {}", a.format)))?;
            let entry = by_stride
                .iter_mut()
                .find(|(s, _)| *s == a.stride)
                .map(|(_, list)| list);
            match entry {
                Some(list) => list.push(wgpu::VertexAttribute {
                    format: vf,
                    offset: a.offset as u64,
                    shader_location: a.location,
                }),
                None => by_stride.push((
                    a.stride,
                    vec![wgpu::VertexAttribute {
                        format: vf,
                        offset: a.offset as u64,
                        shader_location: a.location,
                    }],
                )),
            }
        }
        let layouts = by_stride
            .into_iter()
            .map(|(stride, attributes)| (stride as u64, attributes))
            .collect::<Vec<_>>();
        self.vertex_formats
            .insert(id, Arc::new(VertexFormatEntry { layouts }));
        Ok(())
    }

    pub fn vertex_array_create(
        &mut self,
        id: Id,
        _format_id: Id,
        buffers: &[Id],
        offsets: &[u64],
    ) -> Result<(), u32> {
        let mut bindings = Vec::with_capacity(buffers.len());
        for (i, b) in buffers.iter().enumerate() {
            let entry = self
                .buffers
                .get(b)
                .ok_or_else(|| map_err("vertex array buffer not found"))?;
            bindings.push((entry.buffer.clone(), offsets.get(i).copied().unwrap_or(0)));
        }
        self.vertex_arrays
            .insert(id, Arc::new(VertexArrayEntry { bindings }));
        Ok(())
    }

    pub fn index_array_create(
        &mut self,
        id: Id,
        buffer_id: Id,
        offset: u64,
        count: u32,
    ) -> Result<(), u32> {
        let entry = self
            .buffers
            .get(&buffer_id)
            .ok_or_else(|| map_err("index buffer not found"))?
            .clone();
        // Index type is decided by the C++ side with the buffer's format;
        // detect here by parity of the element count is impossible, so the
        // FFI passes the format separately via index_array_format.
        self.index_arrays.insert(
            id,
            Arc::new(IndexEntry {
                buffer: entry.buffer.clone(),
                offset,
                count,
                format: wgpu::IndexFormat::Uint32,
            }),
        );
        Ok(())
    }

    pub fn index_array_set_format(&mut self, id: Id, uint32: bool) -> Result<(), u32> {
        let e = self
            .index_arrays
            .get(&id)
            .ok_or_else(|| map_err("index array not found"))?;
        let format = if uint32 {
            wgpu::IndexFormat::Uint32
        } else {
            wgpu::IndexFormat::Uint16
        };
        self.index_arrays.insert(
            id,
            Arc::new(IndexEntry {
                buffer: e.buffer.clone(),
                offset: e.offset,
                count: e.count,
                format,
            }),
        );
        Ok(())
    }

    pub fn shader_create(&mut self, id: Id, stages: &[(u32, &[u8])]) -> Result<(), u32> {
        let owned: Vec<(u32, Vec<u8>)> = stages
            .iter()
            .map(|(stage, data)| (*stage, data.to_vec()))
            .collect();
        let (stages_v, reflection) = crate::shader::translate_stages(&owned).map_err(map_err)?;
        let modules = stages_v
            .into_iter()
            .map(|(stage, wgsl)| {
                let label = format!("shader {} stage {}", id, stage);
                let module = self
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(&label),
                        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
                    });
                (stage, module)
            })
            .collect();
        self.shaders.insert(
            id,
            Arc::new(ShaderEntry {
                modules,
                reflection,
            }),
        );
        Ok(())
    }

    fn create_bind_group_layouts(&self, reflection: &ShaderReflection) -> Result<BglSet, u32> {
        let mut layouts = Vec::new();
        let mut kinds = HashMap::new();
        for group in 0..MAX_BIND_GROUPS {
            if group == PUSH_CONSTANT_GROUP {
                layouts.push(None);
                continue;
            }
            let Some(bindings) = reflection.groups.get(&group) else {
                layouts.push(None);
                continue;
            };
            let mut entries = Vec::new();
            for (binding, kind) in bindings {
                let (ty, count) = bgl_entry(kind);
                let count = count.and_then(std::num::NonZeroU32::new);
                entries.push(wgpu::BindGroupLayoutEntry {
                    binding: *binding,
                    visibility: wgpu::ShaderStages::all(),
                    ty,
                    count,
                });
                kinds.insert((group, *binding), kind.clone());
            }
            if entries.is_empty() {
                layouts.push(None);
                continue;
            }
            let bgl = self
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: None,
                    entries: &entries,
                });
            layouts.push(Some(bgl));
        }
        Ok((layouts, kinds))
    }

    fn create_pipeline_layout(
        &self,
        layouts: &[Option<wgpu::BindGroupLayout>],
    ) -> wgpu::PipelineLayout {
        let refs: Vec<Option<&wgpu::BindGroupLayout>> =
            layouts.iter().map(|l| l.as_ref()).collect();
        self.device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &refs,
                immediate_size: self.limits.max_immediate_size,
            })
    }

    pub fn render_pipeline_create(
        &mut self,
        id: Id,
        desc: &crate::consts::FfiRenderPipelineDesc,
        attachments: &[crate::consts::FfiColorBlendAttachment],
        spec: &[crate::consts::FfiSpecConstant],
    ) -> Result<(), u32> {
        let shader = self
            .shaders
            .get(&desc.shader_id)
            .ok_or_else(|| map_err("pipeline shader not found"))?
            .clone_ref();
        let (bgl_list, _kinds) = self.create_bind_group_layouts(&shader.reflection)?;
        let layout = self.create_pipeline_layout(&bgl_list);
        let fbfmt = self
            .fb_formats
            .get(&desc.framebuffer_format)
            .ok_or_else(|| map_err("pipeline framebuffer format not found"))?
            .as_ref()
            .clone();
        let vfmt = self
            .vertex_formats
            .get(&desc.vertex_format)
            .ok_or_else(|| map_err("pipeline vertex format not found"))?
            .clone();
        let mut attr_lists: Vec<Vec<wgpu::VertexAttribute>> = vfmt
            .layouts
            .iter()
            .map(|(_, attrs)| attrs.clone())
            .collect();
        // Only keep attributes the vertex stage actually consumes.
        if shader.reflection.vertex_input_mask != 0 {
            for list in attr_lists.iter_mut() {
                list.retain(|a| {
                    shader.reflection.vertex_input_mask & (1u64 << a.shader_location) != 0
                });
            }
        }
        let strides: Vec<u64> = vfmt.layouts.iter().map(|(s, _)| *s).collect();
        let vertex_layouts: Vec<(u64, Vec<wgpu::VertexAttribute>)> = strides
            .into_iter()
            .zip(attr_lists)
            .filter(|(_, attrs)| !attrs.is_empty())
            .collect();
        let layout_bufs: Vec<wgpu::VertexBufferLayout> = vertex_layouts
            .iter()
            .map(|(stride, attrs)| wgpu::VertexBufferLayout {
                array_stride: *stride,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: attrs.as_slice(),
            })
            .collect();
        let constants: Vec<(String, f64)> = spec
            .iter()
            .filter_map(|c| {
                let name = crate::shader::spec_constant_name(&shader.reflection, c.constant_id)?;
                let v = if c.is_bool != 0 {
                    (c.value_u32 != 0) as i64 as f64
                } else if c.is_float != 0 {
                    f64::from_bits((c.value_u32 as u64) << 32)
                } else {
                    c.value_u32 as f64
                };
                Some((name.to_string(), v))
            })
            .collect();
        let constants: Vec<(&str, f64)> = constants.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let topology = map_primitive(desc.render_primitive)
            .ok_or_else(|| map_err("unsupported render primitive"))?;
        let primitive = wgpu::PrimitiveState {
            topology,
            strip_index_format: None,
            front_face: if desc.front_face == POLYGON_FRONT_FACE_COUNTER_CLOCKWISE {
                wgpu::FrontFace::Ccw
            } else {
                wgpu::FrontFace::Cw
            },
            cull_mode: match desc.polygon_cull_mode {
                CULL_MODE_NONE => None,
                CULL_MODE_FRONT => Some(wgpu::Face::Front),
                CULL_MODE_BACK => Some(wgpu::Face::Back),
                _ => None,
            },
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        };
        let depth_stencil = fbfmt.depth_format.map(|format| {
            let mut stencil = wgpu::StencilState {
                front: wgpu::StencilFaceState::IGNORE,
                back: wgpu::StencilFaceState::IGNORE,
                read_mask: 0xFF,
                write_mask: desc.stencil_write_mask,
            };
            if desc.enable_stencil != 0 {
                let mk = |ops: &[u32; 4]| wgpu::StencilFaceState {
                    compare: map_compare_op(ops[3]),
                    fail_op: map_stencil_op(ops[0]),
                    depth_fail_op: map_stencil_op(ops[2]),
                    pass_op: map_stencil_op(ops[1]),
                };
                stencil.front = mk(&desc.stencil_front);
                stencil.back = mk(&desc.stencil_back);
            }
            wgpu::DepthStencilState {
                format,
                depth_write_enabled: Some(desc.enable_depth_write != 0),
                depth_compare: Some(if desc.enable_depth_test != 0 {
                    map_compare_op(desc.depth_compare_operator)
                } else {
                    wgpu::CompareFunction::Always
                }),
                stencil,
                bias: wgpu::DepthBiasState {
                    constant: desc.depth_bias_constant as i32,
                    slope_scale: desc.depth_bias_slope,
                    clamp: desc.depth_bias_clamp,
                },
            }
        });
        let targets: Vec<Option<wgpu::ColorTargetState>> = fbfmt
            .color_formats
            .iter()
            .enumerate()
            .map(|(i, format)| {
                let a = attachments.get(i).copied().unwrap_or_default();
                if a.write_r == 0 && a.write_g == 0 && a.write_b == 0 && a.write_a == 0 {
                    return None;
                }
                let blend = wgpu::BlendState {
                    color: if a.enable_blend != 0 {
                        wgpu::BlendComponent {
                            src_factor: map_blend_factor(a.src_color_blend_factor),
                            dst_factor: map_blend_factor(a.dst_color_blend_factor),
                            operation: map_blend_op(a.color_blend_op),
                        }
                    } else {
                        wgpu::BlendComponent::REPLACE
                    },
                    alpha: if a.enable_blend != 0 {
                        wgpu::BlendComponent {
                            src_factor: map_blend_factor(a.src_alpha_blend_factor),
                            dst_factor: map_blend_factor(a.dst_alpha_blend_factor),
                            operation: map_blend_op(a.alpha_blend_op),
                        }
                    } else {
                        wgpu::BlendComponent::REPLACE
                    },
                };
                Some(wgpu::ColorTargetState {
                    format: *format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::all(),
                })
            })
            .collect();
        let layout_opts: Vec<Option<wgpu::VertexBufferLayout>> =
            layout_bufs.into_iter().map(Some).collect();
        let label = format!("rp {}", id);
        let vert_module = shader
            .module_for(SHADER_STAGE_VERTEX)
            .ok_or_else(|| map_err("shader has no vertex stage"))?;
        let frag_module = shader
            .module_for(SHADER_STAGE_FRAGMENT)
            .ok_or_else(|| map_err("shader has no fragment stage"))?;
        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&label),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: vert_module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        zero_initialize_workgroup_memory: true,
                    },
                    buffers: &layout_opts,
                },
                primitive,
                depth_stencil,
                multisample: wgpu::MultisampleState {
                    count: samples_to_wgpu(desc.sample_count),
                    mask: u64::MAX,
                    alpha_to_coverage_enabled: desc.enable_alpha_to_coverage != 0,
                },
                fragment: Some(wgpu::FragmentState {
                    module: frag_module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &constants,
                        zero_initialize_workgroup_memory: true,
                    },
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            });
        self.render_pipelines.insert(
            id,
            Arc::new(RenderPipelineEntry {
                pipeline,
                reflection: shader.reflection,
                bind_layouts: bgl_list,
                vertex_layouts,
            }),
        );
        Ok(())
    }

    pub fn compute_pipeline_create(
        &mut self,
        id: Id,
        shader_id: Id,
        spec: &[crate::consts::FfiSpecConstant],
    ) -> Result<(), u32> {
        let shader = self
            .shaders
            .get(&shader_id)
            .ok_or_else(|| map_err("compute shader not found"))?
            .clone_ref();
        let (bgl_list, _kinds) = self.create_bind_group_layouts(&shader.reflection)?;
        let layout = self.create_pipeline_layout(&bgl_list);
        let constants: Vec<(String, f64)> = spec
            .iter()
            .filter_map(|c| {
                let name = crate::shader::spec_constant_name(&shader.reflection, c.constant_id)?;
                let v = if c.is_bool != 0 {
                    (c.value_u32 != 0) as i64 as f64
                } else if c.is_float != 0 {
                    f64::from_bits((c.value_u32 as u64) << 32)
                } else {
                    c.value_u32 as f64
                };
                Some((name.to_string(), v))
            })
            .collect();
        let constants: Vec<(&str, f64)> = constants.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let label = format!("cp {}", id);
        let comp_module = shader
            .module_for(SHADER_STAGE_COMPUTE)
            .ok_or_else(|| map_err("shader has no compute stage"))?;
        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(&label),
                layout: Some(&layout),
                module: comp_module,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &constants,
                    zero_initialize_workgroup_memory: true,
                },
                cache: None,
            });
        self.compute_pipelines.insert(
            id,
            Arc::new(ComputePipelineEntry {
                pipeline,
                reflection: shader.reflection,
                bind_layouts: bgl_list,
            }),
        );
        Ok(())
    }

    /// Build (and cache) the wgpu bind group for `set` against `pipeline`'s
    /// bind group layout for `group`.
    pub fn bind_group_for(
        &self,
        pipeline: Id,
        group: u32,
        set: Id,
    ) -> Result<wgpu::BindGroup, String> {
        let key = BindCacheKey {
            pipeline,
            group,
            set,
        };
        if let Some(bg) = self
            .bind_cache
            .lock()
            .ok()
            .and_then(|c| c.get(&key).cloned())
        {
            return Ok(bg);
        }
        let set_entry = self
            .uniform_sets
            .get(&set)
            .ok_or_else(|| format!("uniform set {} not found", set))?
            .as_ref();
        let (pipeline_layouts, kinds) = {
            if let Some(rp) = self.render_pipelines.get(&pipeline) {
                (rp.bind_layouts.clone(), rp.reflection.groups.clone())
            } else if let Some(cp) = self.compute_pipelines.get(&pipeline) {
                (cp.bind_layouts.clone(), cp.reflection.groups.clone())
            } else {
                return Err(format!("pipeline {} not found", pipeline));
            }
        };
        let Some(bgl) = pipeline_layouts.get(group as usize).cloned().flatten() else {
            return Err(format!(
                "pipeline {} has no bind group layout for group {}",
                pipeline, group
            ));
        };
        let expected = kinds
            .get(&group)
            .ok_or_else(|| format!("pipeline {} has no group {}", pipeline, group))?
            .clone();

        // Phase 1: resolve every binding into concrete objects held in
        // arenas, recording a plan per binding.
        #[derive(Clone, Copy)]
        enum Plan {
            TextureViews { start: usize, end: usize },
            Samplers { start: usize, end: usize },
            Buffer { id: Id },
            StorageTexture { view_index: usize },
        }
        let mut views: Vec<wgpu::TextureView> = Vec::new();
        let mut samplers: Vec<wgpu::Sampler> = Vec::new();
        let mut plans: Vec<(u32, Plan)> = Vec::new();

        for (binding, kind) in &expected {
            let resources: Vec<UniformResource> = set_entry
                .entries
                .iter()
                .copied()
                .filter(|r| r.binding == *binding)
                .collect();
            if resources.is_empty() {
                continue;
            }
            let plan = match kind {
                BindingKind::Texture { .. } => {
                    let start = views.len();
                    for r in &resources {
                        views.push(self.texture_view(r.id)?);
                    }
                    Plan::TextureViews {
                        start,
                        end: views.len(),
                    }
                }
                BindingKind::Sampler { .. } => {
                    let start = samplers.len();
                    for r in &resources {
                        samplers.push(
                            self.samplers
                                .get(&r.id)
                                .cloned()
                                .ok_or_else(|| format!("sampler {} not found", r.id))?,
                        );
                    }
                    Plan::Samplers {
                        start,
                        end: samplers.len(),
                    }
                }
                BindingKind::UniformBuffer { .. } | BindingKind::StorageBuffer { .. } => {
                    Plan::Buffer {
                        id: resources[0].id,
                    }
                }
                BindingKind::StorageTexture { .. } => {
                    views.push(self.texture_view(resources[0].id)?);
                    Plan::StorageTexture {
                        view_index: views.len() - 1,
                    }
                }
            };
            plans.push((*binding, plan));
        }
        if plans.is_empty() {
            return Err(format!(
                "uniform set {} has no resources for group {} bindings",
                set, group
            ));
        }

        // Phase 2: pre-build ref arrays for arrayed bindings, then build the
        // entries referencing the (now fully stable) arenas.
        let mut all_view_refs: Vec<Vec<&wgpu::TextureView>> = Vec::new();
        let mut all_sampler_refs: Vec<Vec<&wgpu::Sampler>> = Vec::new();
        for (_, plan) in &plans {
            match plan {
                Plan::TextureViews { start, end } if end - start > 1 => {
                    all_view_refs.push(views[*start..*end].iter().collect());
                }
                Plan::Samplers { start, end } if end - start > 1 => {
                    all_sampler_refs.push(samplers[*start..*end].iter().collect());
                }
                _ => {}
            }
        }
        let mut view_ref_iter = all_view_refs.iter();
        let mut sampler_ref_iter = all_sampler_refs.iter();
        let mut entries: Vec<wgpu::BindGroupEntry> = Vec::new();
        for (binding, plan) in &plans {
            let resource = match plan {
                Plan::TextureViews { start, end } => {
                    if end - start == 1 {
                        wgpu::BindingResource::TextureView(&views[*start])
                    } else {
                        wgpu::BindingResource::TextureViewArray(view_ref_iter.next().unwrap())
                    }
                }
                Plan::Samplers { start, end } => {
                    if end - start == 1 {
                        wgpu::BindingResource::Sampler(&samplers[*start])
                    } else {
                        wgpu::BindingResource::SamplerArray(sampler_ref_iter.next().unwrap())
                    }
                }
                Plan::Buffer { id } => {
                    let entry = self
                        .buffers
                        .get(id)
                        .ok_or_else(|| format!("buffer {} not found", id))?;
                    wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &entry.buffer,
                        offset: 0,
                        size: None,
                    })
                }
                Plan::StorageTexture { view_index } => {
                    wgpu::BindingResource::TextureView(&views[*view_index])
                }
            };
            entries.push(wgpu::BindGroupEntry {
                binding: *binding,
                resource,
            });
        }

        let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &entries,
        });
        if let Ok(mut cache) = self.bind_cache.lock() {
            cache.insert(key, bg.clone());
        }
        Ok(bg)
    }

    /// (width, height, depth, layers, mipmaps, data_format) of a texture.
    pub fn texture_info(&self, id: Id) -> Option<(u32, u32, u32, u32, u32, u32)> {
        self.textures.get(&id).map(|s| {
            (
                s.width,
                s.height,
                s.depth,
                s.layers,
                s.mipmaps,
                s.data_format,
            )
        })
    }

    pub fn buffer_size(&self, id: Id) -> Option<u64> {
        self.buffers.get(&id).map(|b| b.size)
    }

    pub fn shader_vertex_input_mask(&self, id: Id) -> u64 {
        self.shaders
            .get(&id)
            .map(|s| s.reflection.vertex_input_mask)
            .unwrap_or(0)
    }

    pub fn shader_workgroup_size(&self, id: Id) -> [u32; 3] {
        self.shaders
            .get(&id)
            .map(|s| s.reflection.workgroup_size)
            .unwrap_or([0; 3])
    }

    #[allow(clippy::too_many_arguments)]
    pub fn texture_copy(
        &mut self,
        from: Id,
        to: Id,
        from_x: u32,
        from_y: u32,
        from_z: u32,
        to_x: u32,
        to_y: u32,
        to_z: u32,
        width: u32,
        height: u32,
        depth: u32,
        src_mip: u32,
        dst_mip: u32,
        src_layer: u32,
        dst_layer: u32,
    ) -> Result<(), u32> {
        let src = self
            .textures
            .get(&from)
            .ok_or_else(|| map_err("texture_copy source not found"))?
            .as_ref()
            .clone();
        let dst = self
            .textures
            .get(&to)
            .ok_or_else(|| map_err("texture_copy destination not found"))?
            .as_ref()
            .clone();
        if src.format != dst.format {
            return Err(map_err("texture_copy requires matching formats"));
        }
        self.ensure_encoder_list();
        let mut encoder = self.encoder.take().unwrap();
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &src.texture,
                mip_level: src_mip,
                origin: wgpu::Origin3d {
                    x: from_x,
                    y: from_y,
                    z: from_z + src_layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &dst.texture,
                mip_level: dst_mip,
                origin: wgpu::Origin3d {
                    x: to_x,
                    y: to_y,
                    z: to_z + dst_layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: depth.max(1),
            },
        );
        self.encoder = Some(encoder);
        Ok(())
    }

    fn ensure_encoder_list(&mut self) {
        if self.encoder.is_none() {
            self.encoder = Some(
                self.device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None }),
            );
        }
    }

    pub fn texture_clear(
        &mut self,
        id: Id,
        color: [f32; 4],
        base_mip: u32,
        mipmaps: u32,
        base_layer: u32,
        layers: u32,
    ) -> Result<(), u32> {
        let slot = self
            .textures
            .get(&id)
            .ok_or_else(|| map_err("texture_clear target not found"))?
            .as_ref()
            .clone();
        let mips = if mipmaps == 0 { slot.mipmaps } else { mipmaps };
        let lays = if layers == 0 { slot.layers } else { layers };
        for mip in base_mip..(base_mip + mips).min(slot.mipmaps) {
            for layer in base_layer..(base_layer + lays).min(slot.layers) {
                let view = slot.texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                });
                self.ensure_encoder_list();
                let mut encoder = self.encoder.take().unwrap();
                let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("texture clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(Self::to_color(&color)),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                drop(pass);
                self.encoder = Some(encoder);
            }
        }
        Ok(())
    }

    pub fn texture_resolve_multisample(&mut self, from: Id, to: Id) -> Result<(), u32> {
        let src = self
            .textures
            .get(&from)
            .ok_or_else(|| map_err("resolve source not found"))?
            .as_ref()
            .clone();
        let dst = self
            .textures
            .get(&to)
            .ok_or_else(|| map_err("resolve target not found"))?
            .as_ref()
            .clone();
        let src_view = src.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            ..Default::default()
        });
        let dst_view = dst.texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            ..Default::default()
        });
        self.ensure_encoder_list();
        let mut encoder = self.encoder.take().unwrap();
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("msaa resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &src_view,
                resolve_target: Some(&dst_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        drop(pass);
        self.encoder = Some(encoder);
        Ok(())
    }

    fn to_color(c: &[f32; 4]) -> wgpu::Color {
        wgpu::Color {
            r: c[0] as f64,
            g: c[1] as f64,
            b: c[2] as f64,
            a: c[3] as f64,
        }
    }

    pub fn free(&mut self, kind: u32, id: Id) -> bool {
        match kind {
            RESOURCE_TEXTURE => self.textures.remove(&id).is_some(),
            RESOURCE_SAMPLER => self.samplers.remove(&id).is_some(),
            RESOURCE_BUFFER => self.buffers.remove(&id).is_some(),
            RESOURCE_SHADER => self.shaders.remove(&id).is_some(),
            RESOURCE_UNIFORM_SET => self.uniform_sets.remove(&id).is_some(),
            RESOURCE_RENDER_PIPELINE => self.render_pipelines.remove(&id).is_some(),
            RESOURCE_COMPUTE_PIPELINE => self.compute_pipelines.remove(&id).is_some(),
            RESOURCE_FRAMEBUFFER => self.framebuffers.remove(&id).is_some(),
            RESOURCE_VERTEX_ARRAY => self.vertex_arrays.remove(&id).is_some(),
            RESOURCE_INDEX_ARRAY => self.index_arrays.remove(&id).is_some(),
            _ => false,
        }
    }
}

impl ShaderEntry {
    fn module_for(&self, stage: u32) -> Option<&wgpu::ShaderModule> {
        self.modules
            .iter()
            .find(|(s, _)| *s == stage)
            .map(|(_, m)| m)
    }

    fn clone_ref(&self) -> ShaderEntry {
        ShaderEntry {
            modules: self.modules.clone(),
            reflection: self.reflection.clone(),
        }
    }
}

impl BufferEntry {
    fn clone(&self) -> BufferEntry {
        BufferEntry {
            buffer: self.buffer.clone(),
            size: self.size,
            usage: self.usage,
        }
    }
}

fn bgl_entry(kind: &BindingKind) -> (wgpu::BindingType, Option<u32>) {
    match kind {
        BindingKind::Texture {
            sample_type,
            dimension,
            multisampled,
            arrayed,
        } => {
            let sample_ty = match sample_type {
                crate::shader::SampleType::Float => {
                    wgpu::TextureSampleType::Float { filterable: true }
                }
                crate::shader::SampleType::Uint => wgpu::TextureSampleType::Uint,
                crate::shader::SampleType::Sint => wgpu::TextureSampleType::Sint,
                crate::shader::SampleType::Depth => wgpu::TextureSampleType::Depth,
            };
            (
                wgpu::BindingType::Texture {
                    sample_type: sample_ty,
                    view_dimension: dimension.to_wgpu(),
                    multisampled: *multisampled,
                },
                if *arrayed { Some(u32::MAX / 4) } else { None },
            )
        }
        BindingKind::Sampler { comparison } => (
            wgpu::BindingType::Sampler(if *comparison {
                wgpu::SamplerBindingType::Comparison
            } else {
                wgpu::SamplerBindingType::Filtering
            }),
            None,
        ),
        BindingKind::UniformBuffer { .. } => (
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(4),
            },
            None,
        ),
        BindingKind::StorageBuffer { read_only } => (
            wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage {
                    read_only: *read_only,
                },
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(4),
            },
            None,
        ),
        BindingKind::StorageTexture {
            format,
            dimension,
            write_only,
            ..
        } => (
            wgpu::BindingType::StorageTexture {
                access: if *write_only {
                    wgpu::StorageTextureAccess::WriteOnly
                } else {
                    wgpu::StorageTextureAccess::ReadOnly
                },
                format: format.unwrap_or(wgpu::TextureFormat::Rgba8Unorm),
                view_dimension: dimension.to_wgpu(),
            },
            None,
        ),
    }
}

fn read_back(
    device: &wgpu::Device,
    staging: &wgpu::Buffer,
    out: &mut [u8],
    row_bytes: usize,
    aligned: usize,
    rows: usize,
) -> Result<(), u32> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
    let slice = staging.slice(..);
    slice.map_async(wgpu::MapMode::Read, move |res| {
        let _ = tx.send(res.map_err(|e| e.to_string()));
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    match rx.recv() {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(map_err(format!("map failed: {}", e))),
        Err(_) => return Err(map_err("map channel closed")),
    }
    let data = slice
        .get_mapped_range()
        .map_err(|e| map_err(format!("map range failed: {}", e)))?;
    if rows == 1 {
        let n = out.len().min(row_bytes);
        out[..n].copy_from_slice(&data[..n]);
    } else {
        for r in 0..rows {
            let src = &data[r * aligned..r * aligned + row_bytes];
            let dst_start = r * row_bytes;
            let dst_end = (dst_start + row_bytes).min(out.len());
            out[dst_start..dst_end].copy_from_slice(src);
        }
    }
    drop(data);
    staging.unmap();
    Ok(())
}
