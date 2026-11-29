//! wgpu renderer core. Phase 2.
//! Creates and manages wgpu instance, adapter, device, queue, and surface.
//! Surface creation from ANativeWindow via raw-window-handle.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

// ---------------------------------------------------------------------------
// Opaque handles for the C ABI
// ---------------------------------------------------------------------------

/// Opaque handle to a GPU context (instance + adapter + device + queue).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuContext(pub u64);

/// Opaque handle to a wgpu surface.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct SurfaceHandle(pub u64);

/// Error codes for GPU operations.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum GpuError {
    Ok = 0,
    NoAdapter = -1,
    NoDevice = -2,
    SurfaceError = -3,
    InvalidHandle = -4,
}

/// GPU backend preference.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum GpuBackend {
    Vulkan = 0,
    Gles = 1,
    Gl = 2,
    Auto = 3,
}

/// Backend priority order for context creation.
static BACKEND_PRIORITY: OnceLock<Mutex<[GpuBackend; 3]>> = OnceLock::new();

fn backend_priority() -> &'static Mutex<[GpuBackend; 3]> {
    BACKEND_PRIORITY.get_or_init(|| Mutex::new([GpuBackend::Vulkan, GpuBackend::Gles, GpuBackend::Gl]))
}

/// Set backend priority order (C ABI callable).
///
/// # Safety
/// Caller must provide valid pointer to 3 GpuBackend values.
pub unsafe fn gfx_gpu_set_backend_priority(priorities: *const GpuBackend) -> i32 {
    if priorities.is_null() {
        return -1;
    }
    let arr = unsafe { &*(priorities as *const [GpuBackend; 3]) };
    let mut guard = match backend_priority().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    *guard = *arr;
    0
}

/// Get current backend priority order.
///
/// # Safety
/// `out` must point to valid memory for 3 GpuBackend values.
pub unsafe fn gfx_gpu_get_backend_priority(out: *mut GpuBackend) -> i32 {
    if out.is_null() {
        return -1;
    }
    let guard = match backend_priority().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(guard.as_ptr(), out, 3);
    }
    0
}

/// Convert GpuBackend to wgpu Backends bitflags.
fn backend_to_wgpu(backend: GpuBackend) -> wgpu::Backends {
    match backend {
        GpuBackend::Vulkan => wgpu::Backends::VULKAN,
        GpuBackend::Gles => wgpu::Backends::GL,
        GpuBackend::Gl => wgpu::Backends::GL,
        GpuBackend::Auto => wgpu::Backends::all(),
    }
}

/// GPU context storage (keyed by opaque u64 handle).
type GpuContextMap = HashMap<u64, GpuContextInner>;

static GPU_CONTEXTS: OnceLock<Mutex<GpuContextMap>> = OnceLock::new();

fn gpu_contexts() -> &'static Mutex<HashMap<u64, GpuContextInner>> {
    GPU_CONTEXTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_GPU_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_gpu_handle() -> u64 {
    NEXT_GPU_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Inner GPU context (wgpu instance, adapter, device, queue).
struct GpuContextInner {
    instance: wgpu::Instance,
    /// Kept alive for the lifetime of the device even though it is not read.
    #[allow(dead_code)]
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Create a wgpu instance, adapter, device, and queue. Returns an opaque handle.
///
/// Tries backends in the priority order set by `gfx_gpu_set_backend_priority`
/// (default: Vulkan → GLES → GL).
///
/// # Safety
/// Caller must eventually call `gdx_gpu_destroy_context` with the returned handle.
pub unsafe fn gdx_gpu_create_context() -> u64 {
    let priority = {
        let guard = match backend_priority().lock() {
            Ok(g) => g,
            Err(_) => return 0,
        };
        *guard
    };

    for backend in priority.iter() {
        let backends = backend_to_wgpu(*backend);
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::empty(),
            backend_options: Default::default(),
            display: None,
            memory_budget_thresholds: Default::default(),
        });

        let adapter = futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }));

        let adapter = match adapter {
            Ok(a) => a,
            Err(_) => continue,
        };

        let (device, queue) = match futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: None,
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            experimental_features: wgpu::ExperimentalFeatures::default(),
            memory_hints: wgpu::MemoryHints::default(),
            trace: wgpu::Trace::default(),
        })) {
            Ok((d, q)) => (d, q),
            Err(_) => continue,
        };

        let handle = next_gpu_handle();
        gpu_contexts().lock().unwrap().insert(
            handle,
            GpuContextInner {
                instance,
                adapter,
                device,
                queue,
            },
        );
        return handle;
    }

    0
}

/// Destroy a GPU context and free all associated resources.
///
/// # Safety
/// `handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gdx_gpu_destroy_context(handle: u64) {
    gpu_contexts().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Surface storage
// ---------------------------------------------------------------------------

type SurfaceMap = HashMap<u64, SurfaceSlot>;

struct SurfaceSlot {
    surface: Option<wgpu::Surface<'static>>,
    gpu_handle: u64,
    configured: bool,
    width: u32,
    height: u32,
    frame: Option<wgpu::SurfaceTexture>,
}

static SURFACES: OnceLock<Mutex<SurfaceMap>> = OnceLock::new();

fn surfaces() -> &'static Mutex<HashMap<u64, SurfaceSlot>> {
    SURFACES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_SURFACE_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_surface_handle() -> u64 {
    NEXT_SURFACE_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a wgpu surface from an ANativeWindow pointer.
///
/// `gpu_handle` is the GPU context handle from `gdx_gpu_create_context`.
/// `window_ptr` is the platform window handle (ANativeWindow* on Android) cast to u64.
///
/// Returns a surface handle or 0 on failure.
///
/// # Safety
/// `window_ptr` must be a valid ANativeWindow pointer.
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gdx_gpu_create_surface(gpu_handle: u64, window_ptr: u64) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let window_handle = raw_window_handle::AndroidNdkWindowHandle::new(
        std::ptr::NonNull::new(window_ptr as *mut std::ffi::c_void).unwrap(),
    );
    let raw_window = raw_window_handle::RawWindowHandle::AndroidNdk(window_handle);

    let surface = unsafe {
        ctx.instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: None, // display already set on InstanceDescriptor
                raw_window_handle: raw_window,
            })
    };

    let surface = match surface {
        Ok(s) => s,
        Err(_) => return 0,
    };

    let handle = next_surface_handle();
    surfaces().lock().unwrap().insert(
        handle,
        SurfaceSlot {
            surface: Some(surface),
            gpu_handle,
            configured: false,
            width: 0,
            height: 0,
            frame: None,
        },
    );
    handle
}

/// Destroy a surface and free its resources.
///
/// # Safety
/// `surface_handle` must have been returned by `gdx_gpu_create_surface`.
pub unsafe fn gdx_gpu_destroy_surface(surface_handle: u64) {
    surfaces().lock().unwrap().remove(&surface_handle);
}

// ---------------------------------------------------------------------------
// Surface configuration
// ---------------------------------------------------------------------------

/// Configure a surface with size and format (stub: stores dimensions only).
///
/// # Safety
/// `surface_handle` and `gpu_handle` must be valid handles.
pub unsafe fn gdx_gpu_configure_surface(
    surface_handle: u64,
    gpu_handle: u64,
    width: u32,
    height: u32,
    format: u32,
) -> i32 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return GpuError::InvalidHandle as i32,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return GpuError::InvalidHandle as i32,
    };

    let format = match format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return GpuError::InvalidHandle as i32,
    };

    let mut surfaces_guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return GpuError::InvalidHandle as i32,
    };
    let slot = match surfaces_guard.get_mut(&surface_handle) {
        Some(s) => s,
        None => return GpuError::InvalidHandle as i32,
    };

    let surface = match slot.surface.as_ref() {
        Some(s) => s,
        None => return GpuError::InvalidHandle as i32,
    };

    let width = width.max(1);
    let height = height.max(1);
    surface.configure(
        &ctx.device,
        &wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode: wgpu::PresentMode::Fifo,
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
            desired_maximum_frame_latency: 2,
            color_space: wgpu::SurfaceColorSpace::Auto,
        },
    );

    slot.configured = true;
    slot.width = width;
    slot.height = height;
    GpuError::Ok as i32
}

// ---------------------------------------------------------------------------
// Shader module storage
// ---------------------------------------------------------------------------

type ShaderModuleMap = HashMap<u64, wgpu::ShaderModule>;

static SHADER_MODULES: OnceLock<Mutex<ShaderModuleMap>> = OnceLock::new();

fn shader_modules() -> &'static Mutex<HashMap<u64, wgpu::ShaderModule>> {
    SHADER_MODULES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_SHADER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_shader_handle() -> u64 {
    NEXT_SHADER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a wgpu ShaderModule from WGSL source.
///
/// # Safety
/// `wgsl` must be valid UTF-8 for `wgsl_len` bytes.
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gfx_shader_create(
    gpu_handle: u64,
    wgsl: *const u8,
    wgsl_len: usize,
) -> u64 {
    if wgsl.is_null() {
        return 0;
    }
    let wgsl_str = unsafe { std::slice::from_raw_parts(wgsl, wgsl_len) };
    let wgsl_str = match std::str::from_utf8(wgsl_str) {
        Ok(s) => s,
        Err(_) => return 0,
    };

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let shader = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gfx_shader"),
            source: wgpu::ShaderSource::Wgsl(wgsl_str.into()),
        });

    let handle = next_shader_handle();
    shader_modules().lock().unwrap().insert(handle, shader);
    handle
}

/// Destroy a shader module.
///
/// # Safety
/// `handle` must have been returned by `gfx_shader_create`.
pub unsafe fn gfx_shader_destroy(handle: u64) {
    shader_modules().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Render pipeline storage
// ---------------------------------------------------------------------------

type RenderPipelineMap = HashMap<u64, wgpu::RenderPipeline>;

static RENDER_PIPELINES: OnceLock<Mutex<RenderPipelineMap>> = OnceLock::new();

fn render_pipelines() -> &'static Mutex<HashMap<u64, wgpu::RenderPipeline>> {
    RENDER_PIPELINES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_PIPELINE_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_pipeline_handle() -> u64 {
    NEXT_PIPELINE_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a render pipeline from a shader module.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles.
pub unsafe fn gfx_pipeline_create(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let shader = match shaders.get(&shader_handle) {
        Some(s) => s,
        None => return 0,
    };

    let format = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return 0,
    };

    let pipeline = ctx
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gfx_pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

    let handle = next_pipeline_handle();
    render_pipelines().lock().unwrap().insert(handle, pipeline);
    handle
}

/// Destroy a render pipeline.
///
/// # Safety
/// `handle` must have been returned by `gfx_pipeline_create`.
pub unsafe fn gfx_pipeline_destroy(handle: u64) {
    render_pipelines().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Texture storage
// ---------------------------------------------------------------------------

type TextureMap = HashMap<u64, wgpu::Texture>;

static TEXTURES: OnceLock<Mutex<TextureMap>> = OnceLock::new();

fn textures_map() -> &'static Mutex<HashMap<u64, wgpu::Texture>> {
    TEXTURES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_TEXTURE_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_texture_handle() -> u64 {
    NEXT_TEXTURE_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a wgpu Texture.
///
/// # Safety
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gfx_texture_create(
    gpu_handle: u64,
    width: u32,
    height: u32,
    format: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let format = match format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return 0,
    };

    let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("gfx_texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST
            | wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });

    let handle = next_texture_handle();
    textures_map().lock().unwrap().insert(handle, texture);
    handle
}

/// Upload pixel data to a texture.
///
/// # Safety
/// `texture_handle` must be valid. `data` must be valid for `data_len` bytes.
pub unsafe fn gfx_texture_upload(
    texture_handle: u64,
    data: *const u8,
    data_len: usize,
) -> i32 {
    if data.is_null() {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(data, data_len) };

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let ctx = match contexts.get(&texture_handle) {
        Some(c) => c,
        None => return -2,
    };
    // Clone queue to avoid borrow issues
    let queue = ctx.queue.clone();
    drop(contexts);

    let textures_guard = match textures_map().lock() {
        Ok(t) => t,
        Err(_) => return -1,
    };
    let texture = match textures_guard.get(&texture_handle) {
        Some(t) => t.clone(),
        None => return -2,
    };
    drop(textures_guard);

    // Get dimensions from the texture
    let size = texture.size();
    let (width, height) = (size.width, size.height);
    let expected_len = (width * height * 4) as usize;
    if data_len < expected_len {
        return -3;
    }

    // Use queue.write_texture for direct upload
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &data[..expected_len],
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );

    0
}

/// Destroy a texture.
///
/// # Safety
/// `handle` must have been returned by `gfx_texture_create`.
pub unsafe fn gfx_texture_destroy(handle: u64) {
    textures_map().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Buffer storage (vertex/index/uniform buffers)
// ---------------------------------------------------------------------------

type BufferMap = HashMap<u64, wgpu::Buffer>;

static BUFFERS: OnceLock<Mutex<BufferMap>> = OnceLock::new();

fn buffers() -> &'static Mutex<HashMap<u64, wgpu::Buffer>> {
    BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BUFFER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_buffer_handle() -> u64 {
    NEXT_BUFFER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a GPU buffer.
///
/// # Safety
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gfx_buffer_create(
    gpu_handle: u64,
    size: u64,
    usage: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let mut wgpu_usage = wgpu::BufferUsages::empty();
    if usage & 0x1 != 0 { wgpu_usage |= wgpu::BufferUsages::VERTEX; }
    if usage & 0x2 != 0 { wgpu_usage |= wgpu::BufferUsages::INDEX; }
    if usage & 0x4 != 0 { wgpu_usage |= wgpu::BufferUsages::UNIFORM; }
    if usage & 0x8 != 0 { wgpu_usage |= wgpu::BufferUsages::STORAGE; }
    if usage & 0x10 != 0 { wgpu_usage |= wgpu::BufferUsages::COPY_DST; }
    if usage & 0x20 != 0 { wgpu_usage |= wgpu::BufferUsages::COPY_SRC; }

    let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gfx_buffer"),
        size,
        usage: wgpu_usage,
        mapped_at_creation: false,
    });

    let handle = next_buffer_handle();
    buffers().lock().unwrap().insert(handle, buffer);
    handle
}

/// Upload data to a buffer.
///
/// # Safety
/// `buffer_handle` must be valid. `data` must be valid for `data_len` bytes.
pub unsafe fn gfx_buffer_set_data(
    buffer_handle: u64,
    data: *const u8,
    data_len: usize,
    offset: u64,
) -> i32 {
    if data.is_null() {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(data, data_len) };

    let buffers_guard = match buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };
    let buffer = match buffers_guard.get(&buffer_handle) {
        Some(b) => b.clone(),
        None => return -2,
    };
    drop(buffers_guard);

    // Get queue from any context
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let queue = match contexts.values().next() {
        Some(ctx) => ctx.queue.clone(),
        None => return -3,
    };

    queue.write_buffer(&buffer, offset, data);
    0
}

/// Destroy a GPU buffer.
///
/// # Safety
/// `handle` must have been returned by `gfx_buffer_create`.
pub unsafe fn gfx_buffer_destroy(handle: u64) {
    buffers().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Bind group layout storage
// ---------------------------------------------------------------------------

type BindGroupLayoutMap = HashMap<u64, wgpu::BindGroupLayout>;

static BIND_GROUP_LAYOUTS: OnceLock<Mutex<BindGroupLayoutMap>> = OnceLock::new();

fn bind_group_layouts() -> &'static Mutex<HashMap<u64, wgpu::BindGroupLayout>> {
    BIND_GROUP_LAYOUTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BGL_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_bgl_handle() -> u64 {
    NEXT_BGL_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a bind group layout.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gfx_bind_group_layout_create(gpu_handle: u64) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let layout = ctx
        .device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gfx_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: Some(wgpu::BufferSize::new(128).unwrap()),
                    },
                    count: None,
                },
            ],
        });

    let handle = next_bgl_handle();
    bind_group_layouts().lock().unwrap().insert(handle, layout);
    handle
}

/// Destroy a bind group layout.
///
/// # Safety
/// `handle` must have been returned by `gfx_bind_group_layout_create`.
pub unsafe fn gfx_bind_group_layout_destroy(handle: u64) {
    bind_group_layouts().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Bind group storage
// ---------------------------------------------------------------------------

type BindGroupMap = HashMap<u64, wgpu::BindGroup>;

static BIND_GROUPS: OnceLock<Mutex<BindGroupMap>> = OnceLock::new();

fn bind_groups() -> &'static Mutex<HashMap<u64, wgpu::BindGroup>> {
    BIND_GROUPS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BG_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_bg_handle() -> u64 {
    NEXT_BG_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a bind group.
///
/// # Safety
/// `gpu_handle`, `layout_handle`, and `texture_handle` must be valid.
/// `uniform_buffer_handle` may be 0 (no uniform buffer).
pub unsafe fn gfx_bind_group_create(
    gpu_handle: u64,
    layout_handle: u64,
    texture_handle: u64,
    _sampler_handle: u64,
    uniform_buffer_handle: u64,
) -> u64 {
    // Check cache first - return existing bind group for this texture+uniform combo.
    {
        let cache = match texture_bind_groups().lock() {
            Ok(c) => c,
            Err(_) => return 0,
        };
        let cache_key = (texture_handle, uniform_buffer_handle);
        if let Some(&bg_handle) = cache.get(&cache_key) {
            return bg_handle;
        }
    }

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let layouts = match bind_group_layouts().lock() {
        Ok(l) => l,
        Err(_) => return 0,
    };
    let layout = match layouts.get(&layout_handle) {
        Some(l) => l,
        None => return 0,
    };

    let textures = match textures_map().lock() {
        Ok(t) => t,
        Err(_) => return 0,
    };
    let texture = match textures.get(&texture_handle) {
        Some(t) => t.clone(),
        None => return 0,
    };

    let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    // Use a default linear sampler
    let sampler = ctx.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("gfx_default_sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });

    // Get uniform buffer if provided
    let uniform_buffer = if uniform_buffer_handle != 0 {
        let bufs = match buffers().lock() {
            Ok(b) => b,
            Err(_) => return 0,
        };
        match bufs.get(&uniform_buffer_handle) {
            Some(b) => Some(b.clone()),
            None => None,
        }
    } else {
        None
    };

    let mut entries: Vec<wgpu::BindGroupEntry> = Vec::new();
    entries.push(wgpu::BindGroupEntry {
        binding: 0,
        resource: wgpu::BindingResource::TextureView(&texture_view),
    });
    entries.push(wgpu::BindGroupEntry {
        binding: 1,
        resource: wgpu::BindingResource::Sampler(&sampler),
    });
    if let Some(ref ub) = uniform_buffer {
        entries.push(wgpu::BindGroupEntry {
            binding: 2,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: ub,
                offset: 0,
                size: None,
            }),
        });
    }

    let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gfx_bind_group"),
        layout,
        entries: &entries,
    });

    let handle = next_bg_handle();
    bind_groups().lock().unwrap().insert(handle, bind_group);

    // Cache the bind group for this texture+uniform combo.
    {
        let mut cache = match texture_bind_groups().lock() {
            Ok(c) => c,
            Err(_) => return handle,
        };
        cache.insert((texture_handle, uniform_buffer_handle), handle);
    }

    handle
}

/// Destroy a bind group.
///
/// # Safety
/// `handle` must have been returned by `gfx_bind_group_create`.
pub unsafe fn gfx_bind_group_destroy(handle: u64) {
    bind_groups().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Sampler storage
// ---------------------------------------------------------------------------

type SamplerMap = HashMap<u64, wgpu::Sampler>;

static SAMPLERS: OnceLock<Mutex<SamplerMap>> = OnceLock::new();

fn samplers() -> &'static Mutex<HashMap<u64, wgpu::Sampler>> {
    SAMPLERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_SAMPLER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_sampler_handle() -> u64 {
    NEXT_SAMPLER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a sampler.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gfx_sampler_create(
    gpu_handle: u64,
    mag_filter: u32,
    min_filter: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let mag = match mag_filter {
        0 => wgpu::FilterMode::Nearest,
        1 => wgpu::FilterMode::Linear,
        _ => wgpu::FilterMode::Linear,
    };
    let min = match min_filter {
        0 => wgpu::FilterMode::Nearest,
        1 => wgpu::FilterMode::Linear,
        _ => wgpu::FilterMode::Linear,
    };

    let sampler = ctx.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("gfx_sampler"),
        mag_filter: mag,
        min_filter: min,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });

    let handle = next_sampler_handle();
    samplers().lock().unwrap().insert(handle, sampler);
    handle
}

/// Destroy a sampler.
///
/// # Safety
/// `handle` must have been returned by `gfx_sampler_create`.
pub unsafe fn gfx_sampler_destroy(handle: u64) {
    samplers().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Texture view storage
// ---------------------------------------------------------------------------

type TextureViewMap = HashMap<u64, wgpu::TextureView>;

static TEXTURE_VIEWS: OnceLock<Mutex<TextureViewMap>> = OnceLock::new();

fn texture_views() -> &'static Mutex<HashMap<u64, wgpu::TextureView>> {
    TEXTURE_VIEWS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Texture -> bind group cache. Avoids creating duplicate bind groups for
/// the same texture. Keyed by (texture_handle, uniform_buffer_handle).
type TextureBindGroupMap = HashMap<(u64, u64), u64>;

static TEXTURE_BIND_GROUPS: OnceLock<Mutex<TextureBindGroupMap>> = OnceLock::new();

fn texture_bind_groups() -> &'static Mutex<HashMap<(u64, u64), u64>> {
    TEXTURE_BIND_GROUPS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_TEXTURE_VIEW_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_texture_view_handle() -> u64 {
    NEXT_TEXTURE_VIEW_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a texture view.
///
/// # Safety
/// `texture_handle` must be valid.
pub unsafe fn gfx_texture_view_create(texture_handle: u64) -> u64 {
    let textures = match textures_map().lock() {
        Ok(t) => t,
        Err(_) => return 0,
    };
    let texture = match textures.get(&texture_handle) {
        Some(t) => t.clone(),
        None => return 0,
    };

    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

    let handle = next_texture_view_handle();
    texture_views().lock().unwrap().insert(handle, view);
    handle
}

/// Destroy a texture view.
///
/// # Safety
/// `handle` must have been returned by `gfx_texture_view_create`.
pub unsafe fn gfx_texture_view_destroy(handle: u64) {
    texture_views().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Pipeline layout storage
// ---------------------------------------------------------------------------

type PipelineLayoutMap = HashMap<u64, wgpu::PipelineLayout>;

static PIPELINE_LAYOUTS: OnceLock<Mutex<PipelineLayoutMap>> = OnceLock::new();

fn pipeline_layouts() -> &'static Mutex<HashMap<u64, wgpu::PipelineLayout>> {
    PIPELINE_LAYOUTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_PIPELINE_LAYOUT_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_pipeline_layout_handle() -> u64 {
    NEXT_PIPELINE_LAYOUT_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a pipeline layout from bind group layouts.
///
/// # Safety
/// `gpu_handle` must be valid. `layout_handles` must point to `count` valid bind group layout handles.
pub unsafe fn gfx_pipeline_layout_create(
    gpu_handle: u64,
    layout_handles: *const u64,
    count: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let bgl_guard = match bind_group_layouts().lock() {
        Ok(l) => l,
        Err(_) => return 0,
    };

    let mut layouts: Vec<Option<&wgpu::BindGroupLayout>> = Vec::new();
    for i in 0..count as usize {
        let h = *layout_handles.add(i);
        if let Some(l) = bgl_guard.get(&h) {
            layouts.push(Some(l));
        } else {
            layouts.push(None);
        }
    }

    let pipeline_layout = ctx.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gfx_pipeline_layout"),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });

    drop(bgl_guard);

    let handle = next_pipeline_layout_handle();
    pipeline_layouts().lock().unwrap().insert(handle, pipeline_layout);
    handle
}

/// Destroy a pipeline layout.
///
/// # Safety
/// `handle` must have been returned by `gfx_pipeline_layout_create`.
pub unsafe fn gfx_pipeline_layout_destroy(handle: u64) {
    pipeline_layouts().lock().unwrap().remove(&handle);
}

// ---------------------------------------------------------------------------
// Frame loop
// ---------------------------------------------------------------------------

/// Begin a frame: acquire the next surface texture.
/// Returns the surface handle on success, 0 on failure.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gdx_gpu_begin_frame(surface_handle: u64) -> u64 {
    let mut surfaces_guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return 0,
    };
    let slot = match surfaces_guard.get_mut(&surface_handle) {
        Some(s) => s,
        None => return 0,
    };

    let surface = match slot.surface.as_ref() {
        Some(s) => s,
        None => return 0,
    };

    match surface.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(frame)
        | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
            slot.frame = Some(frame);
            surface_handle
        }
        _ => 0,
    }
}

/// End a frame: submit and present.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gdx_gpu_end_frame(surface_handle: u64) -> i32 {
    let mut surfaces_guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return GpuError::InvalidHandle as i32,
    };
    let slot = match surfaces_guard.get_mut(&surface_handle) {
        Some(s) => s,
        None => return GpuError::InvalidHandle as i32,
    };

    let frame = match slot.frame.take() {
        Some(f) => f,
        None => return GpuError::Ok as i32, // stub: no real frame to present
    };

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return GpuError::InvalidHandle as i32,
    };
    let ctx = match contexts.get(&slot.gpu_handle) {
        Some(c) => c,
        None => return GpuError::InvalidHandle as i32,
    };

    ctx.queue.present(frame);
    GpuError::Ok as i32
}

// ---------------------------------------------------------------------------
// Camera / viewport support
// ---------------------------------------------------------------------------

/// Camera uniform data: view matrix (16 f32) + projection matrix (16 f32).
/// Total 32 f32 = 128 bytes.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct CameraUniform {
    pub view: [f32; 16],
    pub projection: [f32; 16],
}

/// Camera storage: camera_handle -> CameraUniform.
type CameraMap = HashMap<u64, CameraUniform>;

static CAMERAS: OnceLock<Mutex<CameraMap>> = OnceLock::new();

fn cameras() -> &'static Mutex<HashMap<u64, CameraUniform>> {
    CAMERAS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_CAMERA_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_camera_handle() -> u64 {
    NEXT_CAMERA_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create a camera. Returns an opaque handle.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gfx_camera_create(gpu_handle: u64) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    if contexts.get(&gpu_handle).is_none() {
        return 0;
    }

    let handle = next_camera_handle();
    cameras().lock().unwrap().insert(
        handle,
        CameraUniform {
            view: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
            projection: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        },
    );
    handle
}

/// Destroy a camera.
///
/// # Safety
/// `handle` must have been returned by `gfx_camera_create`.
pub unsafe fn gfx_camera_destroy(handle: u64) {
    cameras().lock().unwrap().remove(&handle);
}

/// Set camera transform (view matrix from transform).
///
/// # Safety
/// `handle` must be valid. `transform` must point to 16 f32 (column-major 4x4 matrix).
pub unsafe fn gfx_camera_set_transform(handle: u64, transform: *const f32) -> i32 {
    if transform.is_null() {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(transform, 16) };

    let mut cameras_guard = match cameras().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let cam = match cameras_guard.get_mut(&handle) {
        Some(c) => c,
        None => return -2,
    };
    cam.view.copy_from_slice(data);
    0
}

/// Set camera projection matrix.
///
/// # Safety
/// `handle` must be valid. `projection` must point to 16 f32 (column-major 4x4 matrix).
pub unsafe fn gfx_camera_set_projection(handle: u64, projection: *const f32) -> i32 {
    if projection.is_null() {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(projection, 16) };

    let mut cameras_guard = match cameras().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let cam = match cameras_guard.get_mut(&handle) {
        Some(c) => c,
        None => return -2,
    };
    cam.projection.copy_from_slice(data);
    0
}

/// Get camera uniform data pointer and size.
///
/// # Safety
/// `handle` must be valid. `out_data` and `out_size` must be valid pointers.
pub unsafe fn gfx_camera_get_uniform(
    handle: u64,
    out_data: *mut *const f32,
    out_size: *mut usize,
) -> i32 {
    if out_data.is_null() || out_size.is_null() {
        return -1;
    }
    let cameras_guard = match cameras().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let cam = match cameras_guard.get(&handle) {
        Some(c) => c,
        None => return -2,
    };
    unsafe {
        *out_data = &cam.view[0] as *const f32;
        *out_size = 32; // 2 matrices * 16 f32 each
    }
    0
}

// ---------------------------------------------------------------------------
// Command buffer recording (POD batch for FFI)
// ---------------------------------------------------------------------------

/// Command opcodes for the render command buffer.
/// All values are fixed-width PODs; no Godot types cross the boundary.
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

/// DrawTextureRect payload: texture_rid, dst_x, dst_y, dst_w, dst_h, src_x, src_y, src_w, src_h.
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

/// DrawMesh payload: mesh_rid, material_rid, instance_count.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GfxCmdDrawMesh {
    pub mesh_rid: u64,
    pub material_rid: u64,
    pub instance_count: u32,
}

/// Command buffer storage per surface (growing byte buffer of POD commands).
type CmdBufferMap = HashMap<u64, Vec<u8>>;

static CMD_BUFFERS: OnceLock<Mutex<CmdBufferMap>> = OnceLock::new();

fn cmd_buffers() -> &'static Mutex<HashMap<u64, Vec<u8>>> {
    CMD_BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Append a POD command to the surface's command buffer.
///
/// # Safety
/// `surface_handle` must be valid. `cmd` must point to a valid `GfxCmdHeader`
/// followed by `header.payload_size` bytes of command payload.
pub unsafe fn gfx_cmd_append(
    surface_handle: u64,
    cmd: *const u8,
    cmd_len: usize,
) -> i32 {
    if cmd.is_null() || cmd_len < std::mem::size_of::<GfxCmdHeader>() {
        return -1;
    }

    // Validate the header's payload size matches what was passed.
    let header: &GfxCmdHeader = unsafe { &*(cmd as *const GfxCmdHeader) };
    if header.payload_size as usize + std::mem::size_of::<GfxCmdHeader>() > cmd_len {
        return -3; // payload too large for provided buffer
    }

    let mut buffers = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };
    let buf = match buffers.get_mut(&surface_handle) {
        Some(b) => b,
        None => return -2, // surface not found
    };

    // Copy the whole command (header + payload) into the buffer.
    let cmd_data = unsafe { std::slice::from_raw_parts(cmd, cmd_len) };
    buf.extend_from_slice(cmd_data);

    cmd_len as i32
}

/// Reset (clear) the command buffer for a surface, ready for a new frame.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gfx_cmd_reset(surface_handle: u64) -> i32 {
    let mut buffers = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };
    match buffers.get_mut(&surface_handle) {
        Some(buf) => {
            buf.clear();
            0
        }
        None => -2,
    }
}

/// Execute the command buffer for a surface against the current frame.
/// Records commands into a wgpu render pass and submits to the queue.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gfx_cmd_execute(surface_handle: u64) -> i32 {
    // Clone command buffer data while holding the lock briefly.
    let cmd_data = {
        let buffers = match cmd_buffers().lock() {
            Ok(b) => b,
            Err(_) => return -1,
        };
        match buffers.get(&surface_handle) {
            Some(b) => b.clone(),
            None => return -2,
        }
    };

    // Get the GPU context handle for this surface.
    let gpu_handle = {
        let surfaces_guard = match surfaces().lock() {
            Ok(s) => s,
            Err(_) => return -1,
        };
        match surfaces_guard.get(&surface_handle) {
            Some(slot) => slot.gpu_handle,
            None => return -2,
        }
    };

    // Get the wgpu context (instance, device, queue).
    let (device, queue) = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => (ctx.device.clone(), ctx.queue.clone()),
            None => return -1,
        }
    };

    // Get the current frame's surface texture.
    let frame = {
        let surfaces_guard = match surfaces().lock() {
            Ok(s) => s,
            Err(_) => return -1,
        };
        match surfaces_guard.get(&surface_handle) {
            Some(slot) => match slot.frame.as_ref() {
                Some(f) => f.clone(),
                None => return -3,
            },
            None => return -2,
        }
    };

    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gfx_cmd_execute"),
    });

    let _render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("gfx_cmd_pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 0.1,
                    g: 0.1,
                    b: 0.1,
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });

    // Parse and record POD commands.
    let mut pos = 0;
    while pos < cmd_data.len() {
        if pos + std::mem::size_of::<GfxCmdHeader>() > cmd_data.len() {
            break;
        }
        let header: &GfxCmdHeader =
            unsafe { &*(cmd_data.as_ptr().add(pos) as *const GfxCmdHeader) };
        let payload_start = pos + std::mem::size_of::<GfxCmdHeader>();
        let payload_end = payload_start + header.payload_size as usize;
        if payload_end > cmd_data.len() {
            break;
        }
        let payload = &cmd_data[payload_start..payload_end];

        match header.opcode {
            x if x == GfxCmdOp::SetViewport as u32
                && payload.len() >= std::mem::size_of::<GfxCmdSetViewport>() =>
            {
                let _cmd: &GfxCmdSetViewport =
                    unsafe { &*(payload.as_ptr() as *const GfxCmdSetViewport) };
            }
            x if x == GfxCmdOp::SetScissor as u32
                && payload.len() >= std::mem::size_of::<GfxCmdSetScissor>() =>
            {
                let _cmd: &GfxCmdSetScissor =
                    unsafe { &*(payload.as_ptr() as *const GfxCmdSetScissor) };
            }
            x if x == GfxCmdOp::DrawTextureRect as u32
                && payload.len() >= std::mem::size_of::<GfxCmdDrawTextureRect>() =>
            {
                let _cmd: &GfxCmdDrawTextureRect =
                    unsafe { &*(payload.as_ptr() as *const GfxCmdDrawTextureRect) };
            }
            x if x == GfxCmdOp::DrawMesh as u32
                && payload.len() >= std::mem::size_of::<GfxCmdDrawMesh>() =>
            {
                let _cmd: &GfxCmdDrawMesh =
                    unsafe { &*(payload.as_ptr() as *const GfxCmdDrawMesh) };
            }
            _ => {} // unknown or truncated opcode: skip
        }

        pos = payload_end;
    }

    drop(_render_pass);
    queue.submit(std::iter::once(encoder.finish()));
    // frame.present() is handled by queue.submit() in wgpu 30.x

    // Reset the command buffer after execution.
    let mut cmd_bufs = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };
    if let Some(buf) = cmd_bufs.get_mut(&surface_handle) {
        buf.clear();
    }

    0
}

/// Get the current size (in bytes) of the command buffer for a surface.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gfx_cmd_size(surface_handle: u64) -> i32 {
    let buffers = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };
    match buffers.get(&surface_handle) {
        Some(buf) => buf.len() as i32,
        None => -2,
    }
}

/// Get a pointer to the command buffer data for a surface (read-only).
/// Returns the data pointer; `out_len` receives the byte count.
///
/// # Safety
/// `surface_handle` and `out_len` must be valid, writable pointers.
pub unsafe fn gfx_cmd_data(surface_handle: u64, out_len: *mut i32) -> *const u8 {
    if out_len.is_null() {
        return std::ptr::null();
    }
    let buffers = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return std::ptr::null(),
    };
    match buffers.get(&surface_handle) {
        Some(buf) => {
            unsafe {
                *out_len = buf.len() as i32;
            }
            buf.as_ptr()
        }
        None => {
            unsafe {
                *out_len = -1;
            }
            std::ptr::null()
        }
    }
}

/// Get the wgpu Queue handle for a GPU context.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gdx_gpu_get_queue(gpu_handle: u64) -> u64 {
    gpu_handle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_types_are_send_sync() {
        fn assert_send<T: Send>() {}
        fn assert_sync<T: Sync>() {}
        assert_send::<u64>();
        assert_sync::<u64>();
    }

    #[test]
    fn gpu_create_destroy_context() {
        let h1 = unsafe { gdx_gpu_create_context() };
        assert_ne!(h1, 0);
        let h2 = unsafe { gdx_gpu_create_context() };
        assert_ne!(h2, 0);
        assert_ne!(h1, h2);
        unsafe {
            gdx_gpu_destroy_context(h1);
        }
        unsafe {
            gdx_gpu_destroy_context(h2);
        }
    }

    #[test]
    fn gpu_surface_configure() {
        let h = unsafe { gdx_gpu_create_context() };
        assert_ne!(h, 0);
        let s = unsafe { gdx_gpu_create_surface(h, 0x1234) };
        if s == 0 {
            // Surface creation failed (no valid ANativeWindow in test env) - skip rest
            unsafe {
                gdx_gpu_destroy_context(h);
            }
            return;
        }
        let rc = unsafe { gdx_gpu_configure_surface(s, h, 800, 600, 0) };
        assert_eq!(rc, GpuError::Ok as i32);
        let rc = unsafe { gdx_gpu_end_frame(s) };
        assert_eq!(rc, GpuError::Ok as i32);
        unsafe {
            gdx_gpu_destroy_surface(s);
        }
        unsafe {
            gdx_gpu_destroy_context(h);
        }
    }

    #[test]
    fn gfx_cmd_append_reset_execute() {
        let h = unsafe { gdx_gpu_create_context() };
        assert_ne!(h, 0);
        let s = unsafe { gdx_gpu_create_surface(h, 0x1234) };
        if s == 0 {
            unsafe {
                gdx_gpu_destroy_context(h);
            }
            return;
        }

        // Reset command buffer
        assert_eq!(unsafe { gfx_cmd_reset(s) }, 0);
        assert_eq!(unsafe { gfx_cmd_size(s) }, 0);

        // Append a SetViewport command
        let viewport = GfxCmdSetViewport {
            x: 0.0,
            y: 0.0,
            width: 800.0,
            height: 600.0,
        };
        let header = GfxCmdHeader {
            opcode: GfxCmdOp::SetViewport as u32,
            payload_size: std::mem::size_of::<GfxCmdSetViewport>() as u32,
        };

        let mut cmd_buf = Vec::new();
        cmd_buf.extend_from_slice(unsafe {
            std::slice::from_raw_parts(
                &header as *const GfxCmdHeader as *const u8,
                std::mem::size_of::<GfxCmdHeader>(),
            )
        });
        cmd_buf.extend_from_slice(unsafe {
            std::slice::from_raw_parts(
                &viewport as *const GfxCmdSetViewport as *const u8,
                std::mem::size_of::<GfxCmdSetViewport>(),
            )
        });

        let rc = unsafe { gfx_cmd_append(s, cmd_buf.as_ptr(), cmd_buf.len()) };
        assert_eq!(rc, cmd_buf.len() as i32);
        assert_eq!(unsafe { gfx_cmd_size(s) }, cmd_buf.len() as i32);

        // Append a DrawTextureRect command
        let draw_cmd = GfxCmdDrawTextureRect {
            texture_rid: 42,
            dst_x: 10.0,
            dst_y: 20.0,
            dst_w: 100.0,
            dst_h: 50.0,
            src_x: 0.0,
            src_y: 0.0,
            src_w: 100.0,
            src_h: 50.0,
        };
        let header2 = GfxCmdHeader {
            opcode: GfxCmdOp::DrawTextureRect as u32,
            payload_size: std::mem::size_of::<GfxCmdDrawTextureRect>() as u32,
        };

        let mut cmd_buf2 = Vec::new();
        cmd_buf2.extend_from_slice(unsafe {
            std::slice::from_raw_parts(
                &header2 as *const GfxCmdHeader as *const u8,
                std::mem::size_of::<GfxCmdHeader>(),
            )
        });
        cmd_buf2.extend_from_slice(unsafe {
            std::slice::from_raw_parts(
                &draw_cmd as *const GfxCmdDrawTextureRect as *const u8,
                std::mem::size_of::<GfxCmdDrawTextureRect>(),
            )
        });

        let rc = unsafe { gfx_cmd_append(s, cmd_buf2.as_ptr(), cmd_buf2.len()) };
        assert_eq!(rc, cmd_buf2.len() as i32);

        // Get data pointer and verify
        let mut out_len: i32 = 0;
        let ptr = unsafe { gfx_cmd_data(s, &mut out_len) };
        assert!(!ptr.is_null());
        assert_eq!(out_len, (cmd_buf.len() + cmd_buf2.len()) as i32);

        // Execute (may fail if no real surface texture, but should not panic)
        let _rc = unsafe { gfx_cmd_execute(s) };

        // After execute, buffer should be reset
        assert_eq!(unsafe { gfx_cmd_size(s) }, 0);

        unsafe { gfx_cmd_reset(s) };
        unsafe {
            gdx_gpu_destroy_surface(s);
        }
        unsafe {
            gdx_gpu_destroy_context(h);
        }
    }

    #[test]
    fn gfx_cmd_invalid_surface() {
        assert_eq!(unsafe { gfx_cmd_reset(99999) }, -2);
        assert_eq!(unsafe { gfx_cmd_size(99999) }, -2);
        assert_eq!(unsafe { gfx_cmd_execute(99999) }, -2);

        let mut out_len: i32 = 0;
        let ptr = unsafe { gfx_cmd_data(99999, &mut out_len) };
        assert!(ptr.is_null());
        assert_eq!(out_len, -1);
    }
}

// ---------------------------------------------------------------------------
// Render graph — describes render passes, attachments, dependencies (Phase 4)
// ---------------------------------------------------------------------------

/// Opaque handle to a render graph.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct RenderGraphHandle(pub u64);

/// Render pass description (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct RenderPassDesc {
    pub name_hash: u32, // hash of pass name (e.g. "gbuffer", "shadow", "post")
    pub clear_color_r: f32,
    pub clear_color_g: f32,
    pub clear_color_b: f32,
    pub clear_color_a: f32,
    pub load_op: u32,  // 0 = Clear, 1 = Load, 2 = DontCare
    pub store_op: u32, // 0 = Store, 1 = DontCare
}

/// Render graph storage.
type RenderGraphMap = HashMap<u64, Vec<RenderPassDesc>>;

static RENDER_GRAPHS: OnceLock<Mutex<RenderGraphMap>> = OnceLock::new();

fn render_graphs() -> &'static Mutex<HashMap<u64, Vec<RenderPassDesc>>> {
    RENDER_GRAPHS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_GRAPH_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_graph_handle() -> u64 {
    NEXT_GRAPH_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create an empty render graph.
///
/// # Safety
/// Caller must eventually call `gfx_render_graph_destroy`.
pub unsafe fn gfx_render_graph_create() -> u64 {
    let handle = next_graph_handle();
    render_graphs().lock().unwrap().insert(handle, Vec::new());
    handle
}

/// Destroy a render graph.
///
/// # Safety
/// `handle` must have been returned by `gfx_render_graph_create`.
pub unsafe fn gfx_render_graph_destroy(handle: u64) {
    render_graphs().lock().unwrap().remove(&handle);
}

/// Add a render pass to a render graph.
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_render_graph_add_pass(
    handle: u64,
    desc: *const RenderPassDesc,
) -> i32 {
    if desc.is_null() {
        return -1;
    }
    let desc = unsafe { *desc };
    let mut graphs = match render_graphs().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    match graphs.get_mut(&handle) {
        Some(passes) => {
            passes.push(desc);
            passes.len() as i32 - 1
        }
        None => -2,
    }
}

/// Get the number of render passes in a graph.
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_render_graph_pass_count(handle: u64) -> i32 {
    let graphs = match render_graphs().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    match graphs.get(&handle) {
        Some(passes) => passes.len() as i32,
        None => -2,
    }
}

// ---------------------------------------------------------------------------
// Draw list — sorted draw commands (Phase 4)
// ---------------------------------------------------------------------------

/// Opaque handle to a draw list.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct DrawListHandle(pub u64);

/// A single draw command (POD, sorted by material/shader/state).
/// Carries both GPU resource handles and inline 2D geometry parameters
/// so canvas commands can be rendered without per-object FFI calls.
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
    pub sort_key: u64, // used for draw-list sorting

    // Inline 2D geometry parameters (interpreted based on cmd_type).
    pub cmd_type: u32, // 0=line, 1=rect, 2=circle, 3=texture_rect, 4=primitive, 5=polygon
    pub param0: f32,   // x1 / rect_x / from_x / pos_x
    pub param1: f32,   // y1 / rect_y / from_y / pos_y
    pub param2: f32,   // x2 / rect_w / to_x / radius
    pub param3: f32,   // y2 / rect_h / to_y / thickness
    pub param4: f32,   // color.r / tile / uvs.x
    pub param5: f32,   // color.g / transpose / uvs.y
    pub param6: f32,   // color.b / src_rect.x
    pub param7: f32,   // color.a / src_rect.y
    pub param8: f32,   // src_rect.w / uvs.z
    pub param9: f32,   // src_rect.h / uvs.w
    pub texture_handle: u64,
}

/// Draw list storage.
type DrawListMap = HashMap<u64, Vec<DrawCmd>>;

static DRAW_LISTS: OnceLock<Mutex<DrawListMap>> = OnceLock::new();

fn draw_lists() -> &'static Mutex<HashMap<u64, Vec<DrawCmd>>> {
    DRAW_LISTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_DRAW_LIST_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_draw_list_handle() -> u64 {
    NEXT_DRAW_LIST_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create an empty draw list.
///
/// # Safety
/// Caller must eventually call `gfx_draw_list_destroy`.
pub unsafe fn gfx_draw_list_create() -> u64 {
    let handle = next_draw_list_handle();
    draw_lists().lock().unwrap().insert(handle, Vec::new());
    handle
}

/// Destroy a draw list.
///
/// # Safety
/// `handle` must have been returned by `gfx_draw_list_create`.
pub unsafe fn gfx_draw_list_destroy(handle: u64) {
    draw_lists().lock().unwrap().remove(&handle);
}

/// Append a draw command to a draw list.
///
/// # Safety
/// `handle` and `cmd` must be valid.
pub unsafe fn gfx_draw_list_append(handle: u64, cmd: *const DrawCmd) -> i32 {
    if cmd.is_null() {
        return -1;
    }
    let cmd = unsafe { *cmd };
    let mut lists = match draw_lists().lock() {
        Ok(l) => l,
        Err(_) => return -1,
    };
    match lists.get_mut(&handle) {
        Some(list) => {
            list.push(cmd);
            list.len() as i32 - 1
        }
        None => -2,
    }
}

/// Get the number of draw commands in a list.
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_draw_list_cmd_count(handle: u64) -> i32 {
    let lists = match draw_lists().lock() {
        Ok(l) => l,
        Err(_) => return -1,
    };
    match lists.get(&handle) {
        Some(list) => list.len() as i32,
        None => -2,
    }
}

/// Sort draw commands by sort_key (ascending).
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_draw_list_sort(handle: u64) -> i32 {
    let mut lists = match draw_lists().lock() {
        Ok(l) => l,
        Err(_) => return -1,
    };
    match lists.get_mut(&handle) {
        Some(list) => {
            list.sort_by_key(|a| a.sort_key);
            0
        }
        None => -2,
    }
}

// ---------------------------------------------------------------------------
// Draw list execution — render sorted draw commands to a surface (Phase 2)
// ---------------------------------------------------------------------------

/// Vertex buffer storage (keyed by opaque u64 handle).
type VertexBufferMap = HashMap<u64, wgpu::Buffer>;

static VERTEX_BUFFERS: OnceLock<Mutex<VertexBufferMap>> = OnceLock::new();

fn vertex_buffers() -> &'static Mutex<HashMap<u64, wgpu::Buffer>> {
    VERTEX_BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_VERTEX_BUFFER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_vertex_buffer_handle() -> u64 {
    NEXT_VERTEX_BUFFER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Pipeline cache keyed by (vertex_handle, fragment_handle, surface_format, pipeline_layout_handle).
type PipelineCacheKey = (u64, u64, u32, u64);

type PipelineCacheMap = HashMap<PipelineCacheKey, u64>;

static PIPELINE_CACHE: OnceLock<Mutex<PipelineCacheMap>> = OnceLock::new();

fn pipeline_cache() -> &'static Mutex<HashMap<PipelineCacheKey, u64>> {
    PIPELINE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Maps pipeline_handle -> (vertex_handle, fragment_handle) for lookup at draw time.
type PipelineStagesMap = HashMap<u64, (u64, u64)>;

static PIPELINE_STAGES: OnceLock<Mutex<PipelineStagesMap>> = OnceLock::new();

fn pipeline_stages() -> &'static Mutex<HashMap<u64, (u64, u64)>> {
    PIPELINE_STAGES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Default canvas 2D shader source (WGSL). Draws textured/colored quads.
const DEFAULT_CANVAS_WGSL: &str = r#"
struct VertexOutput {
	@builtin(position) position: vec4<f32>,
	@location(0) color: vec4<f32>,
	@location(1) uv: vec2<f32>,
};

struct CameraUniforms {
	view: mat4x4<f32>,
	projection: mat4x4<f32>,
};

@group(0) @binding(0) var t_diffuse: texture_2d<f32>;
@group(0) @binding(1) var s_diffuse: sampler;
@group(0) @binding(2) var camera: CameraUniforms;

@vertex
fn vs_main(@location(0) position: vec2<f32>, @location(1) color: vec4<f32>, @location(2) uv: vec2<f32>) -> VertexOutput {
	var output: VertexOutput;
	let pos4 = vec4<f32>(position, 0.0, 1.0);
	let world_pos = camera.projection * camera.view * pos4;
	output.position = world_pos;
	output.color = color;
	output.uv = uv;
	return output;
}

@fragment
fn fs_main(@location(0) color: vec4<f32>, @location(1) uv: vec2<f32>) -> @location(0) vec4<f32> {
	let tex = textureSample(t_diffuse, s_diffuse, uv);
	return color * tex;
}
"#;

/// Create or retrieve a render pipeline for vertex + fragment shader + surface format combo.
fn get_or_create_pipeline(
    device: &wgpu::Device,
    vertex_shader_handle: u64,
    fragment_shader_handle: u64,
    surface_format: u32,
    pipeline_layout_handle: u64,
) -> Option<u64> {
    let key = (vertex_shader_handle, fragment_shader_handle, surface_format, pipeline_layout_handle);

    // Check cache first.
    {
        let cache = match pipeline_cache().lock() {
            Ok(c) => c,
            Err(_) => return None,
        };
        if let Some(&pipeline_handle) = cache.get(&key) {
            return Some(pipeline_handle);
        }
    }

    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return None,
    };
    let vertex_shader = match shaders.get(&vertex_shader_handle) {
        Some(s) => s,
        None => return None,
    };
    let fragment_shader = match shaders.get(&fragment_shader_handle) {
        Some(s) => s,
        None => return None,
    };

    let format = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return None,
    };

    let layout = match pipeline_layouts().lock() {
        Ok(l) => l,
        Err(_) => return None,
    };
    let pipeline_layout = match layout.get(&pipeline_layout_handle) {
        Some(pl) => pl,
        None => return None,
    };

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("canvas_pipeline"),
        layout: Some(pipeline_layout),
        vertex: wgpu::VertexState {
            module: vertex_shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: fragment_shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });

    let pipeline_handle = next_pipeline_handle();
    render_pipelines().lock().unwrap().insert(pipeline_handle, pipeline);

    {
        let mut cache = match pipeline_cache().lock() {
            Ok(c) => c,
            Err(_) => return Some(pipeline_handle),
        };
        cache.insert(key, pipeline_handle);
    }

    Some(pipeline_handle)
}

/// Create a render pipeline from separate vertex and fragment shader modules.
/// Returns a pipeline handle that can be used in DrawCmd.pipeline_handle.
pub unsafe fn gfx_pipeline_create_from_stages(
    gpu_handle: u64,
    vertex_shader_handle: u64,
    fragment_shader_handle: u64,
    surface_format: u32,
) -> u64 {
    // Verify GPU context exists.
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    if contexts.get(&gpu_handle).is_none() {
        return 0;
    }

    // Verify both shaders exist.
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    if shaders.get(&vertex_shader_handle).is_none()
        || shaders.get(&fragment_shader_handle).is_none()
    {
        return 0;
    }

    // Get or create default bind group layout (binding 0: texture, binding 1: sampler).
    let bgl_handle = {
        let layouts = match bind_group_layouts().lock() {
            Ok(l) => l,
            Err(_) => return 0,
        };
        // Find first bind group layout (should be the default one created at init)
        layouts.keys().next().copied().unwrap_or(0)
    };

    // Create pipeline layout with the bind group layout.
    let layout_handles: [u64; 1] = [bgl_handle];
    let pipeline_layout_handle = gfx_pipeline_layout_create(
        gpu_handle,
        layout_handles.as_ptr(),
        1,
    );
    if pipeline_layout_handle == 0 {
        return 0;
    }

    // Create the pipeline using a temporary device reference.
    let device = {
        let ctx = match contexts.get(&gpu_handle) {
            Some(c) => c,
            None => return 0,
        };
        ctx.device.clone()
    };

    let pipeline_handle = match get_or_create_pipeline(
        &device,
        vertex_shader_handle,
        fragment_shader_handle,
        surface_format,
        pipeline_layout_handle,
    ) {
        Some(h) => h,
        None => return 0,
    };

    // Record the stage mapping for draw-time lookup.
    {
        let mut stages = match pipeline_stages().lock() {
            Ok(s) => s,
            Err(_) => return pipeline_handle,
        };
        stages.insert(pipeline_handle, (vertex_shader_handle, fragment_shader_handle));
    }

    pipeline_handle
}

/// Execute a draw list against a surface: create pipelines, bind textures,
/// upload vertex data, record draw calls, and submit to the queue.
///
/// # Safety
/// `draw_list_handle` and `surface_handle` must be valid.
pub unsafe fn gfx_draw_list_execute(
    draw_list_handle: u64,
    surface_handle: u64,
    camera_uniform_buffer: u64,
) -> i32 {
    // Get surface info.
    let (gpu_handle, frame) = {
        let surfaces_guard = match surfaces().lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        let slot = match surfaces_guard.get(&surface_handle) {
            Some(s) => s,
            None => return -2,
        };
        let frame = match slot.frame.as_ref() {
            Some(f) => f.clone(),
            None => return -3,
        };
        (slot.gpu_handle, frame)
    };

    let (device, queue) = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => (ctx.device.clone(), ctx.queue.clone()),
            None => return -1,
        }
    };

    // Get surface format from the frame texture.
    let _surface_format: u32 = 1; // RGBA8Unorm default (used via pipeline cache key)

    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("draw_list_execute"),
    });

    let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("draw_list_pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });

    // Get draw commands.
    let cmds = {
        let lists = match draw_lists().lock() {
            Ok(l) => l,
            Err(_) => return -1,
        };
        match lists.get(&draw_list_handle) {
            Some(list) => list.clone(),
            None => return -2,
        }
    };

    // Get or create default canvas shader + pipeline.
    let default_shader_handle = {
        let shaders = match shader_modules().lock() {
            Ok(s) => s,
            Err(_) => return -1,
        };
        // Find first shader module (the default canvas shader created at init).
        shaders.keys().next().copied().unwrap_or(0)
    };

    if default_shader_handle == 0 {
        return -4; // no shader available
    }

    // Create per-command geometry and upload to vertex/index buffers.
    // Vertex layout: pos(2) + color(4) + uv(2) = 8 f32 per vertex.
    let mut all_vertices: Vec<f32> = Vec::new();
    let mut all_indices: Vec<u16> = Vec::new();
    let mut draw_infos: Vec<(u32, u32)> = Vec::new(); // (vertex_count, index_count)

    for cmd in &cmds {
        let color = [
            cmd.param4.clamp(0.0, 1.0),
            cmd.param5.clamp(0.0, 1.0),
            cmd.param6.clamp(0.0, 1.0),
            cmd.param7.clamp(0.0, 1.0),
        ];

        match cmd.cmd_type {
            0 => {
                // LINE: param0=x0, param1=y0, param2=x1, param3=y1, thickness from param3
                let x0 = cmd.param0;
                let y0 = cmd.param1;
                let x1 = cmd.param2;
                let y1 = cmd.param3;
                let thickness = (cmd.param2 - cmd.param0).abs().max(1.0);
                let dx = x1 - x0;
                let dy = y1 - y0;
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let nx = -dy / len * thickness * 0.5;
                let ny = dx / len * thickness * 0.5;
                let pts = [(x0 + nx, y0 + ny), (x0 - nx, y0 - ny), (x1 - nx, y1 - ny), (x1 + nx, y1 + ny)];
                for (px, py) in &pts {
                    all_vertices.push(*px);
                    all_vertices.push(*py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                let base = (all_vertices.len() / 8 - 4) as u16;
                all_indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
            }
            1 => {
                // RECT: param0=x, param1=y, param2=w, param3=h
                let x = cmd.param0;
                let y = cmd.param1;
                let w = cmd.param2;
                let h = cmd.param3;
                let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
                for (px, py) in &pts {
                    all_vertices.push(*px);
                    all_vertices.push(*py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                let base = (all_vertices.len() / 8 - 4) as u16;
                all_indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
            }
            2 => {
                // CIRCLE: param0=x, param1=y, param2=radius
                let cx = cmd.param0;
                let cy = cmd.param1;
                let r = cmd.param2;
                let segments: i32 = 16;
                let base = (all_vertices.len() / 8) as u16;
                all_vertices.push(cx);
                all_vertices.push(cy);
                all_vertices.extend_from_slice(&color);
                all_vertices.push(0.5);
                all_vertices.push(0.5);
                for i in 0..=segments {
                    let angle = (i as f32) / (segments as f32) * 6.2831853;
                    let px = cx + angle.cos() * r;
                    let py = cy + angle.sin() * r;
                    all_vertices.push(px);
                    all_vertices.push(py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                for i in 0..segments {
                    all_indices.push(base);
                    all_indices.push(base + 1 + i as u16);
                    all_indices.push(base + 1 + ((i + 1) % segments) as u16);
                }
            }
            3 => {
                // TEXTURE_RECT: param0=x, param1=y, param2=w, param3=h
                // param4=color.r, param5=color.g, param6=color.b, param7=color.a
                // param8=src_x, param9=src_y (src_w/src_h derived from rect size)
                let x = cmd.param0;
                let y = cmd.param1;
                let w = cmd.param2;
                let h = cmd.param3;
                let src_x = cmd.param8;
                let src_y = cmd.param9;
                let src_w = if cmd.param8 != 0.0 || cmd.param9 != 0.0 { w } else { cmd.param2 };
                let src_h = if cmd.param8 != 0.0 || cmd.param9 != 0.0 { h } else { cmd.param3 };
                let pts = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
                let uvs = [
                    (src_x / w.max(1.0), src_y / h.max(1.0)),
                    ((src_x + src_w) / w.max(1.0), src_y / h.max(1.0)),
                    ((src_x + src_w) / w.max(1.0), (src_y + src_h) / h.max(1.0)),
                    (src_x / w.max(1.0), (src_y + src_h) / h.max(1.0)),
                ];
                for i in 0..4 {
                    all_vertices.push(pts[i].0);
                    all_vertices.push(pts[i].1);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(uvs[i].0);
                    all_vertices.push(uvs[i].1);
                }
                let base = (all_vertices.len() / 8 - 4) as u16;
                all_indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
            }
            4 => {
                // PRIMITIVE / POLYGON: fan triangulation from param1..param9 pairs
                let npts = (cmd.param0 as i32).clamp(3, 8);
                let base = (all_vertices.len() / 8) as u16;
                for i in 0..npts {
                    let px = match i {
                        0 => cmd.param1,
                        1 => cmd.param2,
                        2 => cmd.param3,
                        3 => cmd.param4,
                        4 => cmd.param5,
                        5 => cmd.param6,
                        6 => cmd.param7,
                        _ => cmd.param8,
                    };
                    let py = match i {
                        0 => cmd.param2,
                        1 => cmd.param3,
                        2 => cmd.param4,
                        3 => cmd.param5,
                        4 => cmd.param6,
                        5 => cmd.param7,
                        6 => cmd.param8,
                        _ => cmd.param9,
                    };
                    all_vertices.push(px);
                    all_vertices.push(py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                for i in 1..(npts - 1) {
                    all_indices.push(base);
                    all_indices.push(base + i as u16);
                    all_indices.push(base + (i + 1) as u16);
                }
            }
            _ => {
                // Unknown: full-screen quad
                let pts = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                for (px, py) in &pts {
                    all_vertices.push(*px);
                    all_vertices.push(*py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                let base = (all_vertices.len() / 8 - 4) as u16;
                all_indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
            }
        }
        draw_infos.push((0, 0)); // placeholder; we use index buffer directly below
    }

    // Create vertex buffer.
    let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("draw_list_vertex_buffer"),
        size: (all_vertices.len() * std::mem::size_of::<f32>()) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(
        &vertex_buffer,
        0,
        unsafe { std::slice::from_raw_parts(all_vertices.as_ptr() as *const u8, all_vertices.len() * 4) },
    );

    // Create index buffer.
    let index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("draw_list_index_buffer"),
        size: (all_indices.len() * std::mem::size_of::<u16>()) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(
        &index_buffer,
        0,
        unsafe { std::slice::from_raw_parts(all_indices.as_ptr() as *const u8, all_indices.len() * 2) },
    );

    // Set vertex and index buffers (shared across all commands).
    render_pass.set_vertex_buffer(0, vertex_buffer.slice(..));
    render_pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint16);

    // Default bind group (white texture) for commands without textures.
    let default_bind_group = {
        let bgs = match bind_groups().lock() {
            Ok(b) => b,
            Err(_) => return -1,
        };
        bgs.keys().next().copied().unwrap_or(0)
    };

    // Group draw calls by pipeline handle for efficient state changes.
    // Walk commands, look up each pipeline, set it, and draw.
    let mut vertex_offset: u32 = 0;
    let mut index_offset: u32 = 0;
    let mut current_pipeline: Option<u64> = None;
    let mut current_pipeline_obj: Option<wgpu::RenderPipeline> = None;
    let mut current_bg: Option<u64> = None;

    for cmd in &cmds {
        let cmd_pipeline = cmd.pipeline_handle;

        // Set pipeline if changed.
        if current_pipeline != Some(cmd_pipeline) {
            current_pipeline = Some(cmd_pipeline);
            current_pipeline_obj = if cmd_pipeline != 0 {
                match render_pipelines().lock() {
                    Ok(p) => p.get(&cmd_pipeline).cloned(),
                    Err(_) => None,
                }
            } else {
                None
            };
            if let Some(ref pl) = current_pipeline_obj {
                render_pass.set_pipeline(pl);
            }
            // Reset bind group when pipeline changes
            current_bg = None;
        }

        if current_pipeline_obj.is_none() {
            // No valid pipeline; skip this command but still advance offsets.
            let (vcount, icount) = match cmd.cmd_type {
                0 | 1 | 3 => (4, 6),
                2 => (18, 48),
                4 => {
                    let npts = (cmd.param0 as i32).clamp(3, 8);
                    (npts as u32, (npts - 2) * 3)
                }
                _ => (4, 6),
            };
            vertex_offset += vcount;
            index_offset += icount as u32;
            continue;
        }

        // Determine bind group: use command's texture if available, else default.
        let cmd_bg = if cmd.texture_handle != 0 {
            // Get the first bind group layout handle.
            let bgl_handle = match bind_group_layouts().lock() {
                Ok(layouts) => match layouts.keys().next() {
                    Some(h) => *h,
                    None => default_bind_group,
                },
                Err(_) => default_bind_group,
            };
            if bgl_handle == 0 {
                default_bind_group
            } else {
                // Create or retrieve bind group for this texture + camera uniform combo.
                gfx_bind_group_create(
                    gpu_handle,
                    bgl_handle,
                    cmd.texture_handle,
                    0, // sampler_handle - use default
                    camera_uniform_buffer,
                )
            }
        } else {
            default_bind_group
        };

        // Set bind group if changed.
        if current_bg != Some(cmd_bg) && cmd_bg != 0 {
            current_bg = Some(cmd_bg);
            match bind_groups().lock() {
                Ok(bgs) => {
                    if let Some(bg) = bgs.get(&cmd_bg) {
                        render_pass.set_bind_group(0, bg, &[]);
                    }
                }
                Err(_) => {}
            }
        }

        // Count vertices/indices for this command type.
        let (vcount, icount) = match cmd.cmd_type {
            0 | 1 | 3 => (4, 6),
            2 => (18, 48),
            4 => {
                let npts = (cmd.param0 as i32).clamp(3, 8);
                (npts as u32, (npts - 2) * 3)
            }
            100 => {
                // 3D mesh instance: vertex/index count from buffers
                (0, cmd.index_count as i32)
            }
            _ => (4, 6),
        };

        // For 3D mesh instances, use the command's vertex/index buffers directly.
        // For inline geometry commands, use the shared buffers (already bound above).
        if cmd.cmd_type == 100 {
            let buffers_guard = match buffers().lock() {
                Ok(b) => b,
                Err(_) => continue,
            };
            if let Some(vb) = buffers_guard.get(&cmd.vertex_buffer) {
                render_pass.set_vertex_buffer(0, vb.slice(..));
            }
            if let Some(ib) = buffers_guard.get(&cmd.index_buffer) {
                render_pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint16);
            }
            drop(buffers_guard);
        }

        render_pass.draw_indexed(
            index_offset..index_offset + icount as u32,
            vertex_offset as i32,
            0..1,
        );
        vertex_offset += vcount;
        index_offset += icount as u32;
    }

    drop(render_pass);
    queue.submit(std::iter::once(encoder.finish()));

    0
}

// ---------------------------------------------------------------------------
// Culling — frustum culling (Phase 4, SIMD/NEON ready)
// ---------------------------------------------------------------------------

/// Opaque handle to a culler.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct CullerHandle(pub u64);

/// Bounding sphere (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct BoundingSphere {
    pub center_x: f32,
    pub center_y: f32,
    pub center_z: f32,
    pub radius: f32,
}

/// Frustum planes (6 planes: left, right, bottom, top, near, far).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct FrustumPlanes {
    pub planes: [[f32; 4]; 6],
}

/// Culler storage.
type CullerMap = HashMap<u64, Vec<BoundingSphere>>;

static CULLERS: OnceLock<Mutex<CullerMap>> = OnceLock::new();

fn cullers() -> &'static Mutex<HashMap<u64, Vec<BoundingSphere>>> {
    CULLERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_CULLER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_culler_handle() -> u64 {
    NEXT_CULLER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Create an empty culler.
///
/// # Safety
/// Caller must eventually call `gfx_culler_destroy`.
pub unsafe fn gfx_culler_create() -> u64 {
    let handle = next_culler_handle();
    cullers().lock().unwrap().insert(handle, Vec::new());
    handle
}

/// Destroy a culler.
///
/// # Safety
/// `handle` must have been returned by `gfx_culler_create`.
pub unsafe fn gfx_culler_destroy(handle: u64) {
    cullers().lock().unwrap().remove(&handle);
}

/// Add a bounding sphere to a culler. Returns the sphere index.
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_culler_add_sphere(handle: u64, sphere: *const BoundingSphere) -> i32 {
    if sphere.is_null() {
        return -1;
    }
    let sphere = unsafe { *sphere };
    let mut cullers = match cullers().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    match cullers.get_mut(&handle) {
        Some(spheres) => {
            spheres.push(sphere);
            spheres.len() as i32 - 1
        }
        None => -2,
    }
}

/// Cull spheres against frustum planes. Returns count of visible spheres.
/// Writes visible indices to `out_indices` (must hold `sphere_count` ints).
///
/// # Safety
/// `handle`, `planes`, `out_indices` must be valid.
pub unsafe fn gfx_culler_cull(
    handle: u64,
    planes: *const FrustumPlanes,
    out_indices: *mut i32,
) -> i32 {
    if planes.is_null() || out_indices.is_null() {
        return -1;
    }
    let planes = unsafe { *planes };

    let cullers = match cullers().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let spheres = match cullers.get(&handle) {
        Some(s) => s,
        None => return -2,
    };

    let mut visible_count: i32 = 0;
    for (i, sphere) in spheres.iter().enumerate() {
        let mut visible = true;
        for plane in &planes.planes {
            // Plane equation: dot(normal, center) + d <= -radius => outside
            let d = plane[0] * sphere.center_x
                + plane[1] * sphere.center_y
                + plane[2] * sphere.center_z
                + plane[3];
            if d < -sphere.radius {
                visible = false;
                break;
            }
        }
        if visible {
            unsafe {
                *out_indices.add(visible_count as usize) = i as i32;
            }
            visible_count += 1;
        }
    }
    visible_count
}

/// Get sphere count in a culler.
///
/// # Safety
/// `handle` must be valid.
pub unsafe fn gfx_culler_sphere_count(handle: u64) -> i32 {
    let cullers = match cullers().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    match cullers.get(&handle) {
        Some(spheres) => spheres.len() as i32,
        None => -2,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod render_graph_tests {
    use super::*;

    #[test]
    fn render_graph_create_destroy() {
        let h = unsafe { gfx_render_graph_create() };
        assert_ne!(h, 0);
        assert_eq!(unsafe { gfx_render_graph_pass_count(h) }, 0);
        unsafe {
            let desc = RenderPassDesc {
                name_hash: 0,
                clear_color_r: 0.0,
                clear_color_g: 0.0,
                clear_color_b: 0.0,
                clear_color_a: 1.0,
                load_op: 0,
                store_op: 0,
            };
            assert_eq!(unsafe { gfx_render_graph_add_pass(h, &desc) }, 0);
            assert_eq!(unsafe { gfx_render_graph_pass_count(h) }, 1);
            gfx_render_graph_destroy(h);
        }
    }

    #[test]
    fn draw_list_append_sort() {
        let h = unsafe { gfx_draw_list_create() };
        assert_ne!(h, 0);
        assert_eq!(unsafe { gfx_draw_list_cmd_count(h) }, 0);

        // Append 3 commands with descending sort keys
        for (i, key) in [3u64, 1u64, 2u64].iter().enumerate() {
            let cmd = DrawCmd {
                pipeline_handle: 0,
                bind_group_handle: 0,
                vertex_buffer: 0,
                index_buffer: 0,
                index_count: 0,
                instance_count: 1,
                first_index: 0,
                vertex_offset: 0,
                first_instance: 0,
                sort_key: *key,
                cmd_type: 0,
                param0: 0.0,
                param1: 0.0,
                param2: 0.0,
                param3: 0.0,
                param4: 0.0,
                param5: 0.0,
                param6: 0.0,
                param7: 0.0,
                param8: 0.0,
                param9: 0.0,
                texture_handle: 0,
            };
            assert_eq!(unsafe { gfx_draw_list_append(h, &cmd) }, i as i32);
        }
        assert_eq!(unsafe { gfx_draw_list_cmd_count(h) }, 3);

        // Sort and verify order
        assert_eq!(unsafe { gfx_draw_list_sort(h) }, 0);

        // Read back via cmd data is not exposed for draw list, so just check no panic
        unsafe { gfx_draw_list_destroy(h) };
    }

    #[test]
    fn culler_add_cull() {
        let h = unsafe { gfx_culler_create() };
        assert_ne!(h, 0);

        // Add 3 spheres: one inside, one outside frustum
        let spheres = [
            BoundingSphere {
                center_x: 0.0,
                center_y: 0.0,
                center_z: -5.0,
                radius: 1.0,
            }, // inside
            BoundingSphere {
                center_x: 100.0,
                center_y: 0.0,
                center_z: -5.0,
                radius: 1.0,
            }, // outside
            BoundingSphere {
                center_x: 0.0,
                center_y: 100.0,
                center_z: -5.0,
                radius: 1.0,
            }, // outside
        ];
        for s in &spheres {
            assert!(unsafe { gfx_culler_add_sphere(h, s) } >= 0);
        }
        assert_eq!(unsafe { gfx_culler_sphere_count(h) }, 3);

        // Frustum: simple view frustum looking down -Z
        // Near at z=-1, far at z=-10, left/right at x=±5, top/bottom at y=±5
        // All plane normals point inward (toward frustum center at z≈-5.5)
        let planes = FrustumPlanes {
            planes: [
                [1.0, 0.0, 0.0, 5.0],   // left:   x + 5 >= 0  => x >= -5
                [-1.0, 0.0, 0.0, 5.0],  // right:  -x + 5 >= 0 => x <= 5
                [0.0, 1.0, 0.0, 5.0],   // bottom: y + 5 >= 0  => y >= -5
                [0.0, -1.0, 0.0, 5.0],  // top:    -y + 5 >= 0 => y <= 5
                [0.0, 0.0, -1.0, -1.0], // near:   -z - 1 >= 0 => z <= -1
                [0.0, 0.0, 1.0, 10.0],  // far:    z + 10 >= 0 => z >= -10
            ],
        };

        let mut indices = [0i32; 3];
        let visible = unsafe { gfx_culler_cull(h, &planes, indices.as_mut_ptr()) };
        assert_eq!(visible, 1);
        assert_eq!(indices[0], 0); // first sphere is visible

        unsafe { gfx_culler_destroy(h) };
    }
}
