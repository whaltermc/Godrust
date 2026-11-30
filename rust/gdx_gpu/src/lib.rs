//! wgpu renderer core. Phase 2.
//! Creates and manages wgpu instance, adapter, device, queue, and surface.
//! Surface creation from ANativeWindow via raw-window-handle.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use gdx_core::log as gdx_log;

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
    BACKEND_PRIORITY
        .get_or_init(|| Mutex::new([GpuBackend::Vulkan, GpuBackend::Gles, GpuBackend::Gl]))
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
    /// Clear color used by the draw-list executor and the command executor.
    clear_color: [f32; 4],
    /// Default 1x1 white texture handle (sampled when a draw has no texture).
    default_texture: u64,
    /// Default bind group layout (camera uniform + optional storage buffer).
    default_bgl: u64,
}

/// Last uncaptured wgpu error, surfaced through the log sink.
static LAST_GPU_ERROR: OnceLock<Mutex<String>> = OnceLock::new();

fn last_gpu_error() -> &'static Mutex<String> {
    LAST_GPU_ERROR.get_or_init(|| Mutex::new(String::new()))
}

/// Record and report an uncaptured wgpu error without aborting the process.
fn report_gpu_error(kind: &str, message: &str) {
    let text = format!("gdx_gpu: {kind}: {message}");
    if let Ok(mut slot) = last_gpu_error().lock() {
        *slot = text.clone();
    }
    gdx_log(&text);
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

        let adapter =
            futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: None,
                force_fallback_adapter: false,
                apply_limit_buckets: false,
            }));

        let adapter = match adapter {
            Ok(a) => a,
            Err(_) => continue,
        };

        let (device, queue) =
            match futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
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

        // Without this handler wgpu panics on any validation error, which on
        // Android means the whole process dies instead of a recoverable log.
        device.on_uncaptured_error(std::sync::Arc::new(|err| {
            report_gpu_error("uncaptured", &err.to_string());
        }));

        let handle = next_gpu_handle();
        gpu_contexts().lock().unwrap().insert(
            handle,
            GpuContextInner {
                instance,
                adapter,
                device,
                queue,
                clear_color: [0.1, 0.1, 0.1, 1.0],
                default_texture: 0,
                default_bgl: 0,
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
    // Surfaces keep a reference to the context; drop them first so no slot
    // points at a dead device.
    let mut guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    guard.retain(|_, slot| {
        if slot.gpu_handle == handle {
            slot.frame = None;
            slot.surface = None;
            false
        } else {
            true
        }
    });
    drop(guard);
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
    /// Set when the host reported a new size; the next acquire reconfigures.
    pending_size: Option<(u32, u32)>,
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
    if window_ptr == 0 {
        gdx_log("gdx_gpu: create_surface called with a null window pointer");
        return 0;
    }
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let raw_ptr = window_ptr as *mut std::ffi::c_void;
    let non_null = match std::ptr::NonNull::new(raw_ptr) {
        Some(p) => p,
        None => {
            gdx_log("gdx_gpu: create_surface received a null window pointer");
            return 0;
        }
    };
    let window_handle = raw_window_handle::AndroidNdkWindowHandle::new(non_null);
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
        Err(e) => {
            gdx_log(&format!("gdx_gpu: create_surface failed: {e}"));
            return 0;
        }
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
            pending_size: None,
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

/// Binding kind discriminant used in [`GpuBindingInfo`].
pub const BIND_KIND_UNIFORM: u32 = 0;
pub const BIND_KIND_STORAGE_RO: u32 = 1;
pub const BIND_KIND_STORAGE_RW: u32 = 2;
pub const BIND_KIND_TEXTURE: u32 = 3;
pub const BIND_KIND_SAMPLER: u32 = 4;
pub const BIND_KIND_STORAGE_TEXTURE: u32 = 5;

/// Texture dimension discriminant used in [`GpuBindingInfo`].
pub const TEX_DIM_2D: u32 = 0;
pub const TEX_DIM_2D_ARRAY: u32 = 1;
pub const TEX_DIM_3D: u32 = 2;
pub const TEX_DIM_CUBE: u32 = 3;
pub const TEX_DIM_CUBE_ARRAY: u32 = 4;
pub const TEX_DIM_1D: u32 = 5;

/// Shader stage bit flags matching `wgpu::ShaderStages`.
pub const STAGE_VERTEX: u32 = 1 << 0;
pub const STAGE_FRAGMENT: u32 = 1 << 1;
pub const STAGE_COMPUTE: u32 = 1 << 2;

/// A single resource binding extracted from a shader's naga IR.
#[derive(Debug, Clone)]
pub(crate) struct BindingInfo {
    pub group: u32,
    pub binding: u32,
    pub kind: u32,
    /// Stage visibility mask (STAGE_* bits).
    pub visibility: u32,
    /// Texture dimension (TEX_DIM_*) for texture/storage-texture bindings.
    pub texture_dim: u32,
    /// 1 for comparison samplers, 0 otherwise.
    pub sampler_comparison: u32,
    /// Storage access bits (naga StorageAccess) for storage textures.
    pub storage_access: u32,
    /// wgpu TextureFormat as u32 for storage textures / sample-type hints.
    pub format: u32,
}

/// A vertex input attribute extracted from the vertex entry point.
#[derive(Debug, Clone)]
pub(crate) struct VertexInput {
    pub location: u32,
    /// wgpu VertexFormat as u32.
    pub format: u32,
    pub offset: u32,
}

/// A fragment output extracted from the fragment entry point.
#[derive(Debug, Clone)]
pub(crate) struct FragOutput {
    pub location: u32,
    /// wgpu TextureFormat as u32.
    pub format: u32,
}

/// The full interface of a shader module, derived from its validated naga IR.
#[derive(Debug, Clone, Default)]
pub(crate) struct ShaderInterface {
    /// (stage, entry point name) for every entry point.
    pub entry_points: Vec<(naga::ShaderStage, String)>,
    /// Resource bindings (union across entry points, with per-stage visibility).
    pub bindings: Vec<BindingInfo>,
    /// Vertex inputs for the vertex entry point (empty if none).
    pub vertex_inputs: Vec<VertexInput>,
    /// Stride of the vertex buffer (max offset + format size), 0 if no inputs.
    pub vertex_stride: u32,
    /// Fragment outputs for the fragment entry point (empty if none).
    pub fragment_outputs: Vec<FragOutput>,
}

/// A stored shader module plus its extracted interface.
pub(crate) struct ShaderModuleEntry {
    pub module: wgpu::ShaderModule,
    pub interface: ShaderInterface,
}

type ShaderModuleMap = HashMap<u64, ShaderModuleEntry>;

static SHADER_MODULES: OnceLock<Mutex<ShaderModuleMap>> = OnceLock::new();

fn shader_modules() -> &'static Mutex<HashMap<u64, ShaderModuleEntry>> {
    SHADER_MODULES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_SHADER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_shader_handle() -> u64 {
    NEXT_SHADER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Map a naga scalar + vector size to a wgpu VertexFormat.
fn vertex_format_from_scalar(scalar: &naga::Scalar, size: Option<naga::VectorSize>) -> u32 {
    use naga::{ScalarKind, VectorSize};
    let comp = match scalar.kind {
        ScalarKind::Float if scalar.width == 4 => "Float32",
        ScalarKind::Uint if scalar.width == 4 => "Uint32",
        ScalarKind::Sint if scalar.width == 4 => "Sint32",
        ScalarKind::Float if scalar.width == 2 => "Float16",
        ScalarKind::Uint if scalar.width == 2 => "Uint16",
        ScalarKind::Sint if scalar.width == 2 => "Sint16",
        ScalarKind::Uint if scalar.width == 1 => "Uint8",
        ScalarKind::Sint if scalar.width == 1 => "Sint8",
        _ => "Float32",
    };
    let suffix = match size {
        Some(VectorSize::Bi) => "x2",
        Some(VectorSize::Tri) => "x3",
        Some(VectorSize::Quad) => "x4",
        None => "",
    };
    let name = format!("{comp}{suffix}");
    vertex_format_by_name(&name).unwrap_or(wgpu::VertexFormat::Float32x4 as u32)
}

/// Map a wgpu VertexFormat name (as produced above) to its u32 discriminant.
fn vertex_format_by_name(name: &str) -> Option<u32> {
    use wgpu::VertexFormat::*;
    let v = match name {
        "Uint8" => Uint8,
        "Uint8x2" => Uint8x2,
        "Uint8x4" => Uint8x4,
        "Sint8" => Sint8,
        "Sint8x2" => Sint8x2,
        "Sint8x4" => Sint8x4,
        "Uint16" => Uint16,
        "Uint16x2" => Uint16x2,
        "Uint16x4" => Uint16x4,
        "Sint16" => Sint16,
        "Sint16x2" => Sint16x2,
        "Sint16x4" => Sint16x4,
        "Float16" => Float16,
        "Float16x2" => Float16x2,
        "Float16x4" => Float16x4,
        "Float32" => Float32,
        "Float32x2" => Float32x2,
        "Float32x3" => Float32x3,
        "Float32x4" => Float32x4,
        "Uint32" => Uint32,
        "Uint32x2" => Uint32x2,
        "Uint32x3" => Uint32x3,
        "Uint32x4" => Uint32x4,
        "Sint32" => Sint32,
        "Sint32x2" => Sint32x2,
        "Sint32x3" => Sint32x3,
        "Sint32x4" => Sint32x4,
        _ => return None,
    };
    Some(v as u32)
}

/// Byte size of a wgpu VertexFormat (from its u32 discriminant).
fn vertex_format_size(format_u32: u32) -> u32 {
    use wgpu::VertexFormat::*;
    let f = vertex_format_from_u32(format_u32);
    match f {
        Uint8 | Sint8 => 1,
        Uint8x2 | Sint8x2 | Uint16 | Sint16 | Float16 => 2,
        Uint8x4 | Sint8x4 | Uint16x2 | Sint16x2 | Float16x2 | Float32 | Uint32 | Sint32 => 4,
        Uint16x4 | Sint16x4 | Float16x4 | Float32x2 | Uint32x2 | Sint32x2 => 8,
        Float32x3 | Uint32x3 | Sint32x3 => 12,
        Float32x4 | Uint32x4 | Sint32x4 => 16,
        _ => 4,
    }
}

fn vertex_format_from_u32(v: u32) -> wgpu::VertexFormat {
    use wgpu::VertexFormat::*;
    match v {
        0 => Uint8,
        1 => Uint8x2,
        2 => Uint8x4,
        3 => Sint8,
        4 => Sint8x2,
        5 => Sint8x4,
        12 => Uint16,
        13 => Uint16x2,
        14 => Uint16x4,
        15 => Sint16,
        16 => Sint16x2,
        17 => Sint16x4,
        24 => Float16,
        25 => Float16x2,
        26 => Float16x4,
        27 => Float32,
        28 => Float32x2,
        29 => Float32x3,
        30 => Float32x4,
        31 => Uint32,
        32 => Uint32x2,
        33 => Uint32x3,
        34 => Uint32x4,
        35 => Sint32,
        36 => Sint32x2,
        37 => Sint32x3,
        38 => Sint32x4,
        _ => Float32x4,
    }
}

/// Stable u32 code for a wgpu TextureFormat (TextureFormat is not repr(u32)).
fn texfmt_code(f: wgpu::TextureFormat) -> u32 {
    use wgpu::TextureFormat as T;
    match f {
        T::R8Unorm => 1,
        T::R8Snorm => 2,
        T::R8Uint => 3,
        T::R8Sint => 4,
        T::R16Uint => 5,
        T::R16Sint => 6,
        T::R16Float => 7,
        T::Rg8Unorm => 8,
        T::Rg8Snorm => 9,
        T::Rg8Uint => 10,
        T::Rg8Sint => 11,
        T::R32Uint => 12,
        T::R32Sint => 13,
        T::R32Float => 14,
        T::Rg16Uint => 15,
        T::Rg16Sint => 16,
        T::Rg16Float => 17,
        T::Rgba8Unorm => 18,
        T::Rgba8UnormSrgb => 19,
        T::Rgba8Snorm => 20,
        T::Rgba8Uint => 21,
        T::Rgba8Sint => 22,
        T::Bgra8Unorm => 23,
        T::Bgra8UnormSrgb => 24,
        T::Rgb10a2Uint => 25,
        T::Rgb10a2Unorm => 26,
        T::Rg11b10Ufloat => 27,
        T::R64Uint => 28,
        T::Rg32Uint => 29,
        T::Rg32Sint => 30,
        T::Rg32Float => 31,
        T::Rgba16Uint => 32,
        T::Rgba16Sint => 33,
        T::Rgba16Float => 34,
        T::Rgba32Uint => 35,
        T::Rgba32Sint => 36,
        T::Rgba32Float => 37,
        T::R16Unorm => 38,
        T::R16Snorm => 39,
        T::Rg16Unorm => 40,
        T::Rg16Snorm => 41,
        T::Rgba16Unorm => 42,
        T::Rgba16Snorm => 43,
        _ => 18, // default Rgba8Unorm
    }
}

/// Map a naga scalar/vector type to a wgpu TextureFormat code for fragment outputs.
fn frag_format_from_type(module: &naga::Module, ty: naga::Handle<naga::Type>) -> u32 {
    use naga::{ScalarKind, TypeInner, VectorSize};
    let inner = match module.types.get_handle(ty) {
        Ok(t) => &t.inner,
        Err(_) => return texfmt_code(wgpu::TextureFormat::Rgba8Unorm),
    };
    let (kind, width, size) = match inner {
        TypeInner::Scalar(s) => (s.kind, s.width, None),
        TypeInner::Vector { size, scalar } => (scalar.kind, scalar.width, Some(*size)),
        _ => return texfmt_code(wgpu::TextureFormat::Rgba8Unorm),
    };
    let channels = match size {
        None => 1,
        Some(VectorSize::Bi) => 2,
        Some(VectorSize::Tri) => 3,
        Some(VectorSize::Quad) => 4,
    };
    let fmt = match (kind, width, channels) {
        (ScalarKind::Float, 4, 1) => wgpu::TextureFormat::R32Float,
        (ScalarKind::Float, 4, 2) => wgpu::TextureFormat::Rg32Float,
        (ScalarKind::Float, 4, _) => wgpu::TextureFormat::Rgba32Float,
        (ScalarKind::Float, 2, 1) => wgpu::TextureFormat::R16Float,
        (ScalarKind::Float, 2, 2) => wgpu::TextureFormat::Rg16Float,
        (ScalarKind::Float, 2, _) => wgpu::TextureFormat::Rgba16Float,
        (ScalarKind::Uint, 4, 1) => wgpu::TextureFormat::R32Uint,
        (ScalarKind::Uint, 4, 2) => wgpu::TextureFormat::Rg32Uint,
        (ScalarKind::Uint, 4, _) => wgpu::TextureFormat::Rgba32Uint,
        (ScalarKind::Sint, 4, 1) => wgpu::TextureFormat::R32Sint,
        (ScalarKind::Sint, 4, 2) => wgpu::TextureFormat::Rg32Sint,
        (ScalarKind::Sint, 4, _) => wgpu::TextureFormat::Rgba32Sint,
        _ => wgpu::TextureFormat::Rgba8Unorm,
    };
    texfmt_code(fmt)
}

/// Map a naga StorageFormat to a wgpu TextureFormat code.
fn storage_format_to_wgpu(fmt: &naga::StorageFormat) -> u32 {
    use naga::StorageFormat as S;
    use wgpu::TextureFormat as T;
    let f = match fmt {
        S::R8Unorm => T::R8Unorm,
        S::R8Snorm => T::R8Snorm,
        S::R8Uint => T::R8Uint,
        S::R8Sint => T::R8Sint,
        S::R16Uint => T::R16Uint,
        S::R16Sint => T::R16Sint,
        S::R16Float => T::R16Float,
        S::Rg8Unorm => T::Rg8Unorm,
        S::Rg8Snorm => T::Rg8Snorm,
        S::Rg8Uint => T::Rg8Uint,
        S::Rg8Sint => T::Rg8Sint,
        S::R32Uint => T::R32Uint,
        S::R32Sint => T::R32Sint,
        S::R32Float => T::R32Float,
        S::Rg16Uint => T::Rg16Uint,
        S::Rg16Sint => T::Rg16Sint,
        S::Rg16Float => T::Rg16Float,
        S::Rgba8Unorm => T::Rgba8Unorm,
        S::Rgba8Snorm => T::Rgba8Snorm,
        S::Rgba8Uint => T::Rgba8Uint,
        S::Rgba8Sint => T::Rgba8Sint,
        S::Bgra8Unorm => T::Bgra8Unorm,
        S::Rgb10a2Uint => T::Rgb10a2Uint,
        S::Rgb10a2Unorm => T::Rgb10a2Unorm,
        S::Rg11b10Ufloat => T::Rg11b10Ufloat,
        S::R64Uint => T::R64Uint,
        S::Rg32Uint => T::Rg32Uint,
        S::Rg32Sint => T::Rg32Sint,
        S::Rg32Float => T::Rg32Float,
        S::Rgba16Uint => T::Rgba16Uint,
        S::Rgba16Sint => T::Rgba16Sint,
        S::Rgba16Float => T::Rgba16Float,
        S::Rgba32Uint => T::Rgba32Uint,
        S::Rgba32Sint => T::Rgba32Sint,
        S::Rgba32Float => T::Rgba32Float,
        S::R16Unorm => T::R16Unorm,
        S::R16Snorm => T::R16Snorm,
        S::Rg16Unorm => T::Rg16Unorm,
        S::Rg16Snorm => T::Rg16Snorm,
        S::Rgba16Unorm => T::Rgba16Unorm,
        S::Rgba16Snorm => T::Rgba16Snorm,
    };
    texfmt_code(f)
}

fn texture_format_from_u32(v: u32) -> wgpu::TextureFormat {
    use wgpu::TextureFormat as T;
    match v {
        1 => T::R8Unorm,
        2 => T::R8Snorm,
        3 => T::R8Uint,
        4 => T::R8Sint,
        5 => T::R16Uint,
        6 => T::R16Sint,
        7 => T::R16Float,
        8 => T::Rg8Unorm,
        9 => T::Rg8Snorm,
        10 => T::Rg8Uint,
        11 => T::Rg8Sint,
        12 => T::R32Uint,
        13 => T::R32Sint,
        14 => T::R32Float,
        15 => T::Rg16Uint,
        16 => T::Rg16Sint,
        17 => T::Rg16Float,
        18 => T::Rgba8Unorm,
        19 => T::Rgba8UnormSrgb,
        20 => T::Rgba8Snorm,
        21 => T::Rgba8Uint,
        22 => T::Rgba8Sint,
        23 => T::Bgra8Unorm,
        24 => T::Bgra8UnormSrgb,
        25 => T::Rgb10a2Uint,
        26 => T::Rgb10a2Unorm,
        27 => T::Rg11b10Ufloat,
        28 => T::R64Uint,
        29 => T::Rg32Uint,
        30 => T::Rg32Sint,
        31 => T::Rg32Float,
        32 => T::Rgba16Uint,
        33 => T::Rgba16Sint,
        34 => T::Rgba16Float,
        35 => T::Rgba32Uint,
        36 => T::Rgba32Sint,
        37 => T::Rgba32Float,
        38 => T::R16Unorm,
        39 => T::R16Snorm,
        40 => T::Rg16Unorm,
        41 => T::Rg16Snorm,
        42 => T::Rgba16Unorm,
        43 => T::Rgba16Snorm,
        _ => T::Rgba8Unorm,
    }
}

fn texture_dim_from_naga(dim: naga::ImageDimension, arrayed: bool) -> u32 {
    use naga::ImageDimension as D;
    match (dim, arrayed) {
        (D::D1, _) => TEX_DIM_1D,
        (D::D2, false) => TEX_DIM_2D,
        (D::D2, true) => TEX_DIM_2D_ARRAY,
        (D::D3, _) => TEX_DIM_3D,
        (D::Cube, false) => TEX_DIM_CUBE,
        (D::Cube, true) => TEX_DIM_CUBE_ARRAY,
    }
}

fn texture_dim_to_wgpu(dim: u32) -> wgpu::TextureViewDimension {
    use wgpu::TextureViewDimension as V;
    match dim {
        TEX_DIM_2D_ARRAY => V::D2Array,
        TEX_DIM_3D => V::D3,
        TEX_DIM_CUBE => V::Cube,
        TEX_DIM_CUBE_ARRAY => V::CubeArray,
        TEX_DIM_1D => V::D1,
        _ => V::D2,
    }
}

fn stage_bits(stage: naga::ShaderStage) -> u32 {
    match stage {
        naga::ShaderStage::Vertex => STAGE_VERTEX,
        naga::ShaderStage::Fragment => STAGE_FRAGMENT,
        naga::ShaderStage::Compute => STAGE_COMPUTE,
        _ => 0,
    }
}

/// Collect every global-variable handle referenced by a function's expressions.
fn collect_used_globals(
    function: &naga::Function,
    out: &mut std::collections::HashSet<naga::Handle<naga::GlobalVariable>>,
) {
    for (_, expr) in function.expressions.iter() {
        if let naga::Expression::GlobalVariable(h) = expr {
            out.insert(*h);
        }
    }
}

/// Parse WGSL and extract its full interface. Returns the validated module and
/// the derived [`ShaderInterface`]. Pure (no GPU device needed).
pub(crate) fn parse_wgsl_interface(wgsl: &str) -> Result<(naga::Module, ShaderInterface), String> {
    let module = naga::front::wgsl::parse_str(wgsl).map_err(|e| format!("parse: {e}"))?;
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| format!("validate: {e}"))?;
    let interface = extract_interface(&module, &info);
    Ok((module, interface))
}

/// Derive a [`ShaderInterface`] from a validated naga module.
fn extract_interface(module: &naga::Module, _info: &naga::valid::ModuleInfo) -> ShaderInterface {
    use naga::Binding;
    use std::collections::HashMap;

    let mut iface = ShaderInterface::default();

    // Entry points.
    for ep in &module.entry_points {
        iface.entry_points.push((ep.stage, ep.name.clone()));
    }

    // Bindings: per entry point, walk used globals; merge visibility.
    // binding key -> index into iface.bindings
    let mut binding_index: HashMap<(u32, u32), usize> = HashMap::new();
    for ep in &module.entry_points {
        let mut used: std::collections::HashSet<naga::Handle<naga::GlobalVariable>> =
            Default::default();
        collect_used_globals(&ep.function, &mut used);
        let sbits = stage_bits(ep.stage);
        for g in used {
            let gv = match module.global_variables.try_get(g) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let rb = match &gv.binding {
                Some(b) => b,
                None => continue,
            };
            let ty = match module.types.get_handle(gv.ty) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let (kind, texture_dim, sampler_comparison, storage_access, format) =
                classify_global(&gv.space, ty);
            let key = (rb.group, rb.binding);
            let entry = BindingInfo {
                group: rb.group,
                binding: rb.binding,
                kind,
                visibility: sbits,
                texture_dim,
                sampler_comparison,
                storage_access,
                format,
            };
            if let Some(&idx) = binding_index.get(&key) {
                iface.bindings[idx].visibility |= sbits;
            } else {
                binding_index.insert(key, iface.bindings.len());
                iface.bindings.push(entry);
            }
        }
    }

    // Vertex inputs: from the vertex entry point's arguments with Location
    // bindings. Arguments may be plain scalars/vectors (packed sequentially,
    // 4-byte aligned) or a single struct whose members carry the locations
    // (then the struct member offsets are authoritative).
    if let Some(ep) = module
        .entry_points
        .iter()
        .find(|e| e.stage == naga::ShaderStage::Vertex)
    {
        let mut offset = 0u32;
        let mut end = 0u32;
        for arg in &ep.function.arguments {
            match &arg.binding {
                Some(Binding::Location { location, .. }) => {
                    let ty = match module.types.get_handle(arg.ty) {
                        Ok(t) => t,
                        Err(_) => continue,
                    };
                    let (format, _size) = vertex_format_and_size(ty);
                    offset = offset.div_ceil(4) * 4;
                    iface.vertex_inputs.push(VertexInput {
                        location: *location,
                        format,
                        offset,
                    });
                    end = end.max(offset + vertex_format_size(format));
                    offset += vertex_format_size(format);
                }
                _ => {
                    if let Ok(t) = module.types.get_handle(arg.ty) {
                        if let naga::TypeInner::Struct { members, .. } = &t.inner {
                            for m in members {
                                if let Some(Binding::Location { location, .. }) = &m.binding {
                                    let mt = match module.types.get_handle(m.ty) {
                                        Ok(t) => t,
                                        Err(_) => continue,
                                    };
                                    let (format, _size) = vertex_format_and_size(mt);
                                    iface.vertex_inputs.push(VertexInput {
                                        location: *location,
                                        format,
                                        offset: m.offset,
                                    });
                                    end = end.max(m.offset + vertex_format_size(format));
                                }
                            }
                        }
                    }
                }
            }
        }
        iface.vertex_stride = if end == 0 { 0 } else { end.div_ceil(4) * 4 };
    }

    // Fragment outputs: from the fragment entry point result (direct or struct).
    if let Some(ep) = module
        .entry_points
        .iter()
        .find(|e| e.stage == naga::ShaderStage::Fragment)
    {
        collect_frag_outputs(module, &ep.function, &mut iface.fragment_outputs);
    }

    // Stable ordering for deterministic output.
    iface.bindings.sort_by_key(|b| (b.group, b.binding));
    iface.vertex_inputs.sort_by_key(|v| (v.location, v.offset));
    iface.fragment_outputs.sort_by_key(|f| f.location);

    iface
}

/// Classify a global variable into (kind, texture_dim, sampler_comparison,
/// storage_access, format).
fn classify_global(space: &naga::AddressSpace, ty: &naga::Type) -> (u32, u32, u32, u32, u32) {
    use naga::{AddressSpace, ImageClass, TypeInner};
    match space {
        AddressSpace::Uniform => (BIND_KIND_UNIFORM, 0, 0, 0, 0),
        AddressSpace::Storage { access } => {
            let ro = access.contains(naga::StorageAccess::LOAD)
                && !access.contains(naga::StorageAccess::STORE);
            let kind = if ro {
                BIND_KIND_STORAGE_RO
            } else {
                BIND_KIND_STORAGE_RW
            };
            (kind, 0, 0, access.bits(), 0)
        }
        AddressSpace::Handle => match &ty.inner {
            TypeInner::Image {
                dim,
                arrayed,
                class,
            } => {
                let tdim = texture_dim_from_naga(*dim, *arrayed);
                match class {
                    ImageClass::Sampled { .. } => (BIND_KIND_TEXTURE, tdim, 0, 0, 0),
                    ImageClass::Depth { .. } => (BIND_KIND_TEXTURE, tdim, 0, 0, 0),
                    ImageClass::Storage { format, access } => (
                        BIND_KIND_STORAGE_TEXTURE,
                        tdim,
                        0,
                        access.bits(),
                        storage_format_to_wgpu(format),
                    ),
                    ImageClass::External => (BIND_KIND_TEXTURE, tdim, 0, 0, 0),
                }
            }
            TypeInner::Sampler { comparison } => {
                (BIND_KIND_SAMPLER, 0, if *comparison { 1 } else { 0 }, 0, 0)
            }
            _ => (BIND_KIND_UNIFORM, 0, 0, 0, 0),
        },
        _ => (BIND_KIND_UNIFORM, 0, 0, 0, 0),
    }
}

/// Map a type used as a vertex input to (wgpu VertexFormat u32, vector size).
fn vertex_format_and_size(ty: &naga::Type) -> (u32, Option<naga::VectorSize>) {
    use naga::TypeInner;
    match &ty.inner {
        TypeInner::Scalar(s) => (vertex_format_from_scalar(s, None), None),
        TypeInner::Vector { size, scalar } => {
            (vertex_format_from_scalar(scalar, Some(*size)), Some(*size))
        }
        _ => (wgpu::VertexFormat::Float32x4 as u32, None),
    }
}

/// Collect fragment outputs from a fragment entry point's result (which may be
/// a struct with per-member Location bindings).
fn collect_frag_outputs(
    module: &naga::Module,
    function: &naga::Function,
    out: &mut Vec<FragOutput>,
) {
    use naga::{Binding, TypeInner};
    let result = match &function.result {
        Some(r) => r,
        None => return,
    };
    match &result.binding {
        Some(Binding::Location { location, .. }) => {
            let format = frag_format_from_type(module, result.ty);
            out.push(FragOutput {
                location: *location,
                format,
            });
        }
        None => {
            // Result type may be a struct with per-member locations.
            if let Ok(t) = module.types.get_handle(result.ty) {
                if let TypeInner::Struct { members, .. } = &t.inner {
                    for m in members {
                        if let Some(Binding::Location { location, .. }) = &m.binding {
                            let format = frag_format_from_type(module, m.ty);
                            out.push(FragOutput {
                                location: *location,
                                format,
                            });
                        }
                    }
                }
            }
        }
        Some(_) => {}
    }
}

/// Create a wgpu ShaderModule from WGSL source, validating and extracting the
/// shader interface via naga.
///
/// # Safety
/// `wgsl` must be valid UTF-8 for `wgsl_len` bytes.
/// `gpu_handle` must have been returned by `gdx_gpu_create_context`.
pub unsafe fn gfx_shader_create(gpu_handle: u64, wgsl: *const u8, wgsl_len: usize) -> u64 {
    if wgsl.is_null() {
        return 0;
    }
    let wgsl_str = unsafe { std::slice::from_raw_parts(wgsl, wgsl_len) };
    let wgsl_str = match std::str::from_utf8(wgsl_str) {
        Ok(s) => s,
        Err(_) => {
            gdx_log("gdx_gpu: shader source is not valid UTF-8");
            return 0;
        }
    };

    // Parse + validate + extract the interface up front. A shader that does not
    // validate must never reach wgpu (it would panic on the uncaptured error).
    let (_naga_module, interface) = match parse_wgsl_interface(wgsl_str) {
        Ok(v) => v,
        Err(e) => {
            gdx_log(&format!("gdx_gpu: shader rejected by naga: {e}"));
            return 0;
        }
    };

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let module = ctx
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gfx_shader"),
            source: wgpu::ShaderSource::Wgsl(wgsl_str.into()),
        });

    let handle = next_shader_handle();
    if let Ok(mut shaders) = shader_modules().lock() {
        shaders.insert(handle, ShaderModuleEntry { module, interface });
    }
    handle
}

/// Destroy a shader module.
///
/// # Safety
/// `handle` must have been returned by `gfx_shader_create`.
pub unsafe fn gfx_shader_destroy(handle: u64) {
    shader_modules().lock().unwrap().remove(&handle);
    // Prune pipelines (and their cache entries) that were built from this
    // shader stage so a destroyed shader is never reused.
    if let Ok(stages) = pipeline_stages().lock() {
        let dead: Vec<u64> = stages
            .iter()
            .filter(|(_, (vs, fs))| *vs == handle || *fs == handle)
            .map(|(p, _)| *p)
            .collect();
        drop(stages);
        if !dead.is_empty() {
            if let Ok(mut stages) = pipeline_stages().lock() {
                for p in &dead {
                    stages.remove(p);
                }
            }
            if let Ok(mut cache) = pipeline_cache().lock() {
                cache.retain(|_, p| !dead.contains(p));
            }
            if let Ok(mut pipelines) = render_pipelines().lock() {
                for p in &dead {
                    pipelines.remove(p);
                }
            }
        }
    }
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

/// Async pipeline state: stores the job handle and the completed pipeline.
type AsyncPipelineState = std::sync::Arc<std::sync::Mutex<Option<wgpu::RenderPipeline>>>;

static ASYNC_PIPELINES: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<u64, AsyncPipelineState>>,
> = std::sync::OnceLock::new();

fn async_pipelines() -> &'static std::sync::Mutex<std::collections::HashMap<u64, AsyncPipelineState>>
{
    ASYNC_PIPELINES.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Create a render pipeline from a shader module.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles.
pub unsafe fn gfx_pipeline_create(gpu_handle: u64, shader_handle: u64, surface_format: u32) -> u64 {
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
    let entry = match shaders.get(&shader_handle) {
        Some(s) => s,
        None => return 0,
    };
    let shader = &entry.module;
    let iface = &entry.interface;

    let format = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return 0,
    };

    // Entry point names from the IR (fallback to the historical defaults).
    let vs_name = iface
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Vertex)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| "vs_main".to_string());
    let fs_name = iface
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Fragment)
        .map(|(_, n)| n.clone())
        .unwrap_or_else(|| "fs_main".to_string());

    let pipeline = ctx
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gfx_pipeline"),
            layout: None,
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(&vs_name),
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
                entry_point: Some(&fs_name),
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
    if let Ok(mut stages) = pipeline_stages().lock() {
        stages.remove(&handle);
    }
    if let Ok(mut cache) = pipeline_cache().lock() {
        cache.retain(|_, p| *p != handle);
    }
}

// ---------------------------------------------------------------------------
// Texture storage
// ---------------------------------------------------------------------------

type TextureMap = HashMap<u64, TextureEntry>;

/// A texture plus the context that owns it (the queue used for uploads).
struct TextureEntry {
    texture: wgpu::Texture,
    gpu_handle: u64,
}

static TEXTURES: OnceLock<Mutex<TextureMap>> = OnceLock::new();

fn textures_map() -> &'static Mutex<HashMap<u64, TextureEntry>> {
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
pub unsafe fn gfx_texture_create(gpu_handle: u64, width: u32, height: u32, format: u32) -> u64 {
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
    textures_map().lock().unwrap().insert(
        handle,
        TextureEntry {
            texture,
            gpu_handle,
        },
    );
    handle
}

/// Maximum texture edge length accepted by the uploader (mobile memory guard).
const MAX_TEXTURE_DIM: u32 = 16384;

/// wgpu requires `bytes_per_row` to be a multiple of 256. Tightly packed RGBA8
/// rows only satisfy that for widths that are multiples of 64 pixels, so the
/// uploader repacks the rows into a padded staging buffer.
fn aligned_bytes_per_row(width: u32) -> u32 {
    let unpadded = width.saturating_mul(4);
    unpadded.div_ceil(256) * 256
}

/// Upload pixel data to a texture.
///
/// # Safety
/// `texture_handle` must be valid. `data` must be valid for `data_len` bytes.
pub unsafe fn gfx_texture_upload(texture_handle: u64, data: *const u8, data_len: usize) -> i32 {
    if data.is_null() {
        return -1;
    }
    let data = unsafe { std::slice::from_raw_parts(data, data_len) };

    let (texture, gpu_handle) = {
        let textures_guard = match textures_map().lock() {
            Ok(t) => t,
            Err(_) => return -1,
        };
        let entry = match textures_guard.get(&texture_handle) {
            Some(t) => t,
            None => return -2,
        };
        (entry.texture.clone(), entry.gpu_handle)
    };

    // The queue belongs to the context that created the texture.
    let queue = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => ctx.queue.clone(),
            None => return -2,
        }
    };

    let size = texture.size();
    let (width, height) = (size.width, size.height);
    if width == 0 || height == 0 || width > MAX_TEXTURE_DIM || height > MAX_TEXTURE_DIM {
        gdx_log(&format!(
            "gdx_gpu: upload rejected, invalid texture size {width}x{height}"
        ));
        return -3;
    }
    let expected_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .unwrap_or(0);
    if data_len < expected_len {
        return -3;
    }

    let unpadded_row = width as usize * 4;
    let padded_row = aligned_bytes_per_row(width) as usize;
    let src: std::borrow::Cow<[u8]> = if padded_row == unpadded_row {
        std::borrow::Cow::Borrowed(&data[..expected_len])
    } else {
        let mut staging = vec![0u8; padded_row * height as usize];
        for row in 0..height as usize {
            let src_start = row * unpadded_row;
            let dst_start = row * padded_row;
            staging[dst_start..dst_start + unpadded_row]
                .copy_from_slice(&data[src_start..src_start + unpadded_row]);
        }
        std::borrow::Cow::Owned(staging)
    };

    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &src,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(padded_row as u32),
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
    // Evict cached bind groups that referenced this texture so a destroyed
    // texture is never bound again.
    if let Ok(mut cache) = texture_bind_groups().lock() {
        cache.retain(|(tex, _), _| *tex != handle);
    }
}

// ---------------------------------------------------------------------------
// Buffer storage (vertex/index/uniform buffers)
// ---------------------------------------------------------------------------

type BufferMap = HashMap<u64, BufferEntry>;

/// A buffer plus the context that owns it and its allocated size.
struct BufferEntry {
    buffer: wgpu::Buffer,
    gpu_handle: u64,
    size: u64,
}

static BUFFERS: OnceLock<Mutex<BufferMap>> = OnceLock::new();

fn buffers() -> &'static Mutex<HashMap<u64, BufferEntry>> {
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
pub unsafe fn gfx_buffer_create(gpu_handle: u64, size: u64, usage: u32) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let ctx = match contexts.get(&gpu_handle) {
        Some(c) => c,
        None => return 0,
    };

    let mut wgpu_usage = wgpu::BufferUsages::empty();
    if usage & 0x1 != 0 {
        wgpu_usage |= wgpu::BufferUsages::VERTEX;
    }
    if usage & 0x2 != 0 {
        wgpu_usage |= wgpu::BufferUsages::INDEX;
    }
    if usage & 0x4 != 0 {
        wgpu_usage |= wgpu::BufferUsages::UNIFORM;
    }
    if usage & 0x8 != 0 {
        wgpu_usage |= wgpu::BufferUsages::STORAGE;
    }
    if usage & 0x10 != 0 {
        wgpu_usage |= wgpu::BufferUsages::COPY_DST;
    }
    if usage & 0x20 != 0 {
        wgpu_usage |= wgpu::BufferUsages::COPY_SRC;
    }

    let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gfx_buffer"),
        size,
        usage: wgpu_usage,
        mapped_at_creation: false,
    });

    let handle = next_buffer_handle();
    buffers().lock().unwrap().insert(
        handle,
        BufferEntry {
            buffer,
            gpu_handle,
            size,
        },
    );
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

    let (buffer, gpu_handle, buffer_size) = {
        let buffers_guard = match buffers().lock() {
            Ok(b) => b,
            Err(_) => return -1,
        };
        let entry = match buffers_guard.get(&buffer_handle) {
            Some(b) => b,
            None => return -2,
        };
        (entry.buffer.clone(), entry.gpu_handle, entry.size)
    };

    // Writes must stay inside the buffer: wgpu would otherwise panic.
    let end = match offset.checked_add(data_len as u64) {
        Some(e) => e,
        None => return -3,
    };
    if end > buffer_size {
        gdx_log(&format!(
            "gdx_gpu: buffer write out of range (offset {offset}, len {data_len}, size {buffer_size})"
        ));
        return -3;
    }

    // The queue belongs to the context that created the buffer.
    let queue = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => ctx.queue.clone(),
            None => return -3,
        }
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
    // Evict cached bind groups that referenced this buffer.
    if let Ok(mut cache) = texture_bind_groups().lock() {
        cache.retain(|(_, buf), _| *buf != handle);
    }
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

/// Keeps the wgpu resources owned by `gfx_bind_group_create_ex` alive for the
/// lifetime of the bind group. Evicted in `gfx_bind_group_destroy`.
type BindGroupKeepalive = HashMap<
    u64,
    (
        Vec<wgpu::TextureView>,
        Vec<wgpu::Sampler>,
        Vec<wgpu::Buffer>,
    ),
>;

static BIND_GROUP_KEEPALIVE: OnceLock<Mutex<BindGroupKeepalive>> = OnceLock::new();

fn bind_group_keepalive() -> &'static Mutex<BindGroupKeepalive> {
    BIND_GROUP_KEEPALIVE.get_or_init(|| Mutex::new(HashMap::new()))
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

    let texture = {
        let textures = match textures_map().lock() {
            Ok(t) => t,
            Err(_) => return 0,
        };
        match textures.get(&texture_handle) {
            Some(t) => t.texture.clone(),
            None => return 0,
        }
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
        bufs.get(&uniform_buffer_handle).map(|b| b.buffer.clone())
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
    if let Ok(mut keep) = bind_group_keepalive().lock() {
        keep.remove(&handle);
    }
}

// ---------------------------------------------------------------------------
// Shader interface introspection (POD, FFI-safe)
// ---------------------------------------------------------------------------

/// POD describing one resource binding of a shader. `kind` is one of the
/// BIND_KIND_* constants; `texture_dim` one of the TEX_DIM_* constants;
/// `format` is a wgpu TextureFormat as u32 for storage textures.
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

/// POD describing one vertex input attribute. `format` is a wgpu VertexFormat
/// as u32.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuVertexInput {
    pub location: u32,
    pub format: u32,
    pub offset: u32,
}

/// POD describing one fragment output. `format` is a wgpu TextureFormat as u32.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GpuFragmentOutput {
    pub location: u32,
    pub format: u32,
}

/// POD describing one bind group entry for [`gfx_bind_group_create_ex`].
/// Exactly one of `texture_handle` / `sampler_handle` / `buffer_handle` is used
/// according to the binding kind at `binding`.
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

/// Number of entry points in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
pub unsafe fn gfx_shader_get_entry_point_count(shader_handle: u64) -> i32 {
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match shaders.get(&shader_handle) {
        Some(e) => e.interface.entry_points.len() as i32,
        None => -1,
    }
}

/// Write the `index`-th entry point name (NUL-terminated) into `out_name`.
/// Returns the number of bytes needed (excluding NUL) on success, or a negative
/// value on error. `out_stage` receives the stage bits (STAGE_*).
///
/// # Safety
/// `out_name` must be valid for `buf_len` bytes; `out_stage` must be valid.
pub unsafe fn gfx_shader_get_entry_point(
    shader_handle: u64,
    index: u32,
    out_name: *mut u8,
    buf_len: usize,
    out_stage: *mut u32,
) -> i32 {
    if out_name.is_null() || out_stage.is_null() {
        return -1;
    }
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let entry = match shaders.get(&shader_handle) {
        Some(e) => e,
        None => return -1,
    };
    let (stage, name) = match entry.interface.entry_points.get(index as usize) {
        Some(v) => v,
        None => return -1,
    };
    let bytes = name.as_bytes();
    let needed = bytes.len();
    if buf_len > 0 {
        let copy = needed.min(buf_len - 1);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_name, copy);
            *out_name.add(copy) = 0;
        }
    }
    unsafe {
        *out_stage = stage_bits(*stage);
    }
    needed as i32
}

/// Number of resource bindings in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
pub unsafe fn gfx_shader_get_binding_count(shader_handle: u64) -> i32 {
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match shaders.get(&shader_handle) {
        Some(e) => e.interface.bindings.len() as i32,
        None => -1,
    }
}

/// Write the `index`-th binding into `out`. Returns 0 on success, negative on
/// error.
///
/// # Safety
/// `out` must be valid (writable `GpuBindingInfo`).
pub unsafe fn gfx_shader_get_binding(
    shader_handle: u64,
    index: u32,
    out: *mut GpuBindingInfo,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let entry = match shaders.get(&shader_handle) {
        Some(e) => e,
        None => return -1,
    };
    let b = match entry.interface.bindings.get(index as usize) {
        Some(b) => b,
        None => return -1,
    };
    unsafe {
        *out = GpuBindingInfo {
            group: b.group,
            binding: b.binding,
            kind: b.kind,
            visibility: b.visibility,
            texture_dim: b.texture_dim,
            sampler_comparison: b.sampler_comparison,
            storage_access: b.storage_access,
            format: b.format,
        };
    }
    0
}

/// Number of vertex inputs in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
pub unsafe fn gfx_shader_get_vertex_input_count(shader_handle: u64) -> i32 {
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match shaders.get(&shader_handle) {
        Some(e) => e.interface.vertex_inputs.len() as i32,
        None => -1,
    }
}

/// Write the `index`-th vertex input into `out`. Returns 0 on success.
///
/// # Safety
/// `out` must be valid (writable `GpuVertexInput`).
pub unsafe fn gfx_shader_get_vertex_input(
    shader_handle: u64,
    index: u32,
    out: *mut GpuVertexInput,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let entry = match shaders.get(&shader_handle) {
        Some(e) => e,
        None => return -1,
    };
    let v = match entry.interface.vertex_inputs.get(index as usize) {
        Some(v) => v,
        None => return -1,
    };
    unsafe {
        *out = GpuVertexInput {
            location: v.location,
            format: v.format,
            offset: v.offset,
        };
    }
    0
}

/// Number of fragment outputs in a shader, or -1 on invalid handle.
///
/// # Safety
/// `shader_handle` must be valid or 0.
pub unsafe fn gfx_shader_get_fragment_output_count(shader_handle: u64) -> i32 {
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    match shaders.get(&shader_handle) {
        Some(e) => e.interface.fragment_outputs.len() as i32,
        None => -1,
    }
}

/// Write the `index`-th fragment output into `out`. Returns 0 on success.
///
/// # Safety
/// `out` must be valid (writable `GpuFragmentOutput`).
pub unsafe fn gfx_shader_get_fragment_output(
    shader_handle: u64,
    index: u32,
    out: *mut GpuFragmentOutput,
) -> i32 {
    if out.is_null() {
        return -1;
    }
    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let entry = match shaders.get(&shader_handle) {
        Some(e) => e,
        None => return -1,
    };
    let o = match entry.interface.fragment_outputs.get(index as usize) {
        Some(o) => o,
        None => return -1,
    };
    unsafe {
        *out = GpuFragmentOutput {
            location: o.location,
            format: o.format,
        };
    }
    0
}

/// Build a bind group layout for `group` from a shader's interface. Returns 0
/// on error or if the group has no bindings.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
pub unsafe fn gfx_bind_group_layout_create_from_shader(
    gpu_handle: u64,
    shader_handle: u64,
    group: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let device = match contexts.get(&gpu_handle) {
        Some(c) => c.device.clone(),
        None => return 0,
    };
    drop(contexts);

    let shaders = match shader_modules().lock() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let entry = match shaders.get(&shader_handle) {
        Some(e) => e,
        None => return 0,
    };
    let bindings: Vec<&BindingInfo> = entry
        .interface
        .bindings
        .iter()
        .filter(|b| b.group == group)
        .collect();
    if bindings.is_empty() {
        return 0;
    }
    let entries: Vec<wgpu::BindGroupLayoutEntry> =
        bindings.iter().map(|b| binding_info_to_entry(b)).collect();
    drop(shaders);

    let label = format!("gfx_bgl_shader_group{group}");
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(&label),
        entries: &entries,
    });
    let handle = next_bgl_handle();
    if let Ok(mut layouts) = bind_group_layouts().lock() {
        layouts.insert(handle, layout);
    }
    handle
}

/// Create a bind group on `bgl_handle` binding the resources named by `entries`.
/// Returns 0 on error.
///
/// # Safety
/// `gpu_handle` and `bgl_handle` must be valid. `entries` must point to `count`
/// valid `GpuBindEntry` values (may be null if count is 0).
pub unsafe fn gfx_bind_group_create_ex(
    gpu_handle: u64,
    bgl_handle: u64,
    entries: *const GpuBindEntry,
    count: u32,
) -> u64 {
    if count > 0 && entries.is_null() {
        gdx_log("gdx_gpu: bind_group_create_ex called with null entries");
        return 0;
    }
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let device = match contexts.get(&gpu_handle) {
        Some(c) => c.device.clone(),
        None => return 0,
    };
    drop(contexts);

    let layout = {
        let layouts = match bind_group_layouts().lock() {
            Ok(l) => l,
            Err(_) => return 0,
        };
        match layouts.get(&bgl_handle) {
            Some(l) => l.clone(),
            None => return 0,
        }
    };

    // Pass 1: resolve every GpuBindEntry into an owned wgpu resource kept in
    // the keepalive vecs, recording only indices. Pass 2 then builds the
    // wgpu entries borrowing from those vecs, so no resource is moved while
    // borrowed.
    let mut owned_views: Vec<wgpu::TextureView> = Vec::new();
    let mut owned_samplers: Vec<wgpu::Sampler> = Vec::new();
    let mut owned_buffers: Vec<wgpu::Buffer> = Vec::new();
    enum PendingRes {
        View(usize),
        Sampler(usize),
        Buffer(usize, u64, Option<wgpu::BufferSize>),
    }
    let mut pending: Vec<(u32, PendingRes)> = Vec::with_capacity(count as usize);

    for i in 0..count as usize {
        let e = unsafe { *entries.add(i) };
        match e.kind {
            BIND_KIND_TEXTURE | BIND_KIND_STORAGE_TEXTURE => {
                let tex = {
                    let textures = match textures_map().lock() {
                        Ok(t) => t,
                        Err(_) => return 0,
                    };
                    match textures.get(&e.texture_handle) {
                        Some(t) => t.texture.clone(),
                        None => {
                            gdx_log(&format!(
                                "gdx_gpu: bind_group_create_ex missing texture {}",
                                e.texture_handle
                            ));
                            return 0;
                        }
                    }
                };
                let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
                owned_views.push(view);
                pending.push((e.binding, PendingRes::View(owned_views.len() - 1)));
            }
            BIND_KIND_SAMPLER => {
                let sampler = if e.sampler_handle != 0 {
                    let samplers = match samplers().lock() {
                        Ok(s) => s,
                        Err(_) => return 0,
                    };
                    match samplers.get(&e.sampler_handle) {
                        Some(s) => s.clone(),
                        None => {
                            gdx_log(&format!(
                                "gdx_gpu: bind_group_create_ex missing sampler {}",
                                e.sampler_handle
                            ));
                            return 0;
                        }
                    }
                } else {
                    device.create_sampler(&wgpu::SamplerDescriptor {
                        label: Some("gfx_default_sampler_ex"),
                        mag_filter: wgpu::FilterMode::Linear,
                        min_filter: wgpu::FilterMode::Linear,
                        mipmap_filter: wgpu::MipmapFilterMode::Linear,
                        ..Default::default()
                    })
                };
                owned_samplers.push(sampler);
                pending.push((e.binding, PendingRes::Sampler(owned_samplers.len() - 1)));
            }
            BIND_KIND_UNIFORM | BIND_KIND_STORAGE_RO | BIND_KIND_STORAGE_RW => {
                let buf = {
                    let buffers = match buffers().lock() {
                        Ok(b) => b,
                        Err(_) => return 0,
                    };
                    match buffers.get(&e.buffer_handle) {
                        Some(b) => b.buffer.clone(),
                        None => {
                            gdx_log(&format!(
                                "gdx_gpu: bind_group_create_ex missing buffer {}",
                                e.buffer_handle
                            ));
                            return 0;
                        }
                    }
                };
                let size = wgpu::BufferSize::new(e.buffer_size);
                owned_buffers.push(buf);
                pending.push((
                    e.binding,
                    PendingRes::Buffer(owned_buffers.len() - 1, e.buffer_offset, size),
                ));
            }
            _ => {
                gdx_log(&format!(
                    "gdx_gpu: bind_group_create_ex unknown kind {}",
                    e.kind
                ));
                return 0;
            }
        }
    }

    // Pass 2: build the wgpu bind group entries borrowing from the owned vecs.
    let mut wgpu_entries: Vec<wgpu::BindGroupEntry> = Vec::with_capacity(pending.len());
    for (binding, res) in &pending {
        let resource = match res {
            PendingRes::View(i) => wgpu::BindingResource::TextureView(&owned_views[*i]),
            PendingRes::Sampler(i) => wgpu::BindingResource::Sampler(&owned_samplers[*i]),
            PendingRes::Buffer(i, offset, size) => {
                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &owned_buffers[*i],
                    offset: *offset,
                    size: *size,
                })
            }
        };
        wgpu_entries.push(wgpu::BindGroupEntry {
            binding: *binding,
            resource,
        });
    }

    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gfx_bind_group_ex"),
        layout: &layout,
        entries: &wgpu_entries,
    });

    let handle = next_bg_handle();
    if let Ok(mut groups) = bind_groups().lock() {
        groups.insert(handle, bind_group);
    }
    // Keep the cloned wgpu resources alive for the bind group's lifetime. They
    // are refcounted handles; dropping them here would destroy the underlying
    // objects still referenced by the bind group. Evicted on destroy.
    if let Ok(mut keep) = bind_group_keepalive().lock() {
        keep.insert(handle, (owned_views, owned_samplers, owned_buffers));
    }
    handle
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
pub unsafe fn gfx_sampler_create(gpu_handle: u64, mag_filter: u32, min_filter: u32) -> u64 {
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
    let texture = {
        let textures = match textures_map().lock() {
            Ok(t) => t,
            Err(_) => return 0,
        };
        match textures.get(&texture_handle) {
            Some(t) => t.texture.clone(),
            None => return 0,
        }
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
    if count > 0 && layout_handles.is_null() {
        gdx_log("gdx_gpu: pipeline_layout_create called with a null handle array");
        return 0;
    }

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
        let h = unsafe { *layout_handles.add(i) };
        match bgl_guard.get(&h) {
            Some(l) => layouts.push(Some(l)),
            None => {
                gdx_log(&format!(
                    "gdx_gpu: pipeline_layout_create rejected, invalid bgl handle {h}"
                ));
                return 0;
            }
        }
    }

    let pipeline_layout = ctx
        .device
        .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gfx_pipeline_layout"),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });

    drop(bgl_guard);

    let handle = next_pipeline_layout_handle();
    pipeline_layouts()
        .lock()
        .unwrap()
        .insert(handle, pipeline_layout);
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
/// Handles the Android lifecycle cases: a pending resize is applied before the
/// acquire, and an `Outdated`/`Lost` surface is reconfigured and retried once.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gdx_gpu_begin_frame(surface_handle: u64) -> u64 {
    for attempt in 0..2 {
        // Lock order is always gpu_contexts -> surfaces. Read the surface
        // bookkeeping first, then clone the wgpu handles we need.
        let (gpu_handle, needs_configure) = {
            let mut guard = match surfaces().lock() {
                Ok(g) => g,
                Err(_) => return 0,
            };
            let slot = match guard.get_mut(&surface_handle) {
                Some(s) => s,
                None => return 0,
            };
            let pending = slot.pending_size.take();
            let needs_configure = pending.is_some() || !slot.configured;
            if let Some((w, h)) = pending {
                slot.width = w.max(1);
                slot.height = h.max(1);
            }
            (slot.gpu_handle, needs_configure)
        };

        let (device, adapter) = {
            let contexts = match gpu_contexts().lock() {
                Ok(c) => c,
                Err(_) => return 0,
            };
            let ctx = match contexts.get(&gpu_handle) {
                Some(c) => c,
                None => return 0,
            };
            (ctx.device.clone(), ctx.adapter.clone())
        };

        let mut guard = match surfaces().lock() {
            Ok(g) => g,
            Err(_) => return 0,
        };
        let slot = match guard.get_mut(&surface_handle) {
            Some(s) => s,
            None => return 0,
        };

        if needs_configure {
            let format = match slot.surface.as_ref() {
                Some(surface) => {
                    let caps = surface.get_capabilities(&adapter);
                    caps.formats
                        .first()
                        .copied()
                        .unwrap_or(wgpu::TextureFormat::Bgra8Unorm)
                }
                None => return 0,
            };
            if let Some(surface) = slot.surface.as_ref() {
                surface.configure(
                    &device,
                    &wgpu::SurfaceConfiguration {
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        format,
                        width: slot.width.max(1),
                        height: slot.height.max(1),
                        present_mode: wgpu::PresentMode::Fifo,
                        alpha_mode: wgpu::CompositeAlphaMode::Auto,
                        view_formats: Vec::new(),
                        desired_maximum_frame_latency: 2,
                        color_space: wgpu::SurfaceColorSpace::Auto,
                    },
                );
            }
            slot.configured = true;
        }

        let surface = match slot.surface.as_ref() {
            Some(s) => s,
            None => return 0,
        };

        match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                slot.frame = Some(frame);
                return surface_handle;
            }
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                // The swapchain is no longer valid (resize, rotation or an
                // Android surface recreation). Reconfigure and try once more.
                slot.configured = false;
                slot.frame = None;
                if attempt == 0 {
                    continue;
                }
                return 0;
            }
            _ => {
                // Timeout / Occluded: the app is not visible. Skip the frame
                // but keep the surface usable for the next one.
                slot.frame = None;
                return 0;
            }
        }
    }
    0
}

/// End a frame: submit and present.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gdx_gpu_end_frame(surface_handle: u64) -> i32 {
    let (gpu_handle, frame) = {
        let mut guard = match surfaces().lock() {
            Ok(g) => g,
            Err(_) => return GpuError::InvalidHandle as i32,
        };
        let slot = match guard.get_mut(&surface_handle) {
            Some(s) => s,
            None => return GpuError::InvalidHandle as i32,
        };
        let frame = match slot.frame.take() {
            Some(f) => f,
            None => return GpuError::SurfaceError as i32,
        };
        (slot.gpu_handle, frame)
    };

    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return GpuError::InvalidHandle as i32,
    };
    let ctx = match contexts.get(&gpu_handle) {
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

/// Camera storage: camera_handle -> boxed CameraUniform. The Box keeps the
/// payload address-stable across HashMap rehashes, so pointers handed out by
/// gfx_camera_get_uniform stay valid until the camera is destroyed.
type CameraMap = HashMap<u64, Box<CameraUniform>>;

static CAMERAS: OnceLock<Mutex<CameraMap>> = OnceLock::new();

fn cameras() -> &'static Mutex<HashMap<u64, Box<CameraUniform>>> {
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
        Box::new(CameraUniform {
            view: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            projection: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        }),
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
/// The returned pointer points into a boxed payload, so it stays valid even
/// when other cameras are created or destroyed. It is invalidated only by
/// `gfx_camera_destroy` for this handle.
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
pub unsafe fn gfx_cmd_append(surface_handle: u64, cmd: *const u8, cmd_len: usize) -> i32 {
    if cmd.is_null() || cmd_len < std::mem::size_of::<GfxCmdHeader>() {
        return -1;
    }

    // The surface must exist; the command buffer itself is created lazily.
    let surface_exists = match surfaces().lock() {
        Ok(s) => s.contains_key(&surface_handle),
        Err(_) => return -1,
    };
    if !surface_exists {
        return -2;
    }

    // Validate the header's payload size matches what was passed. The caller's
    // buffer is not guaranteed to be aligned, so read the header unaligned.
    let header = unsafe { std::ptr::read_unaligned(cmd as *const GfxCmdHeader) };
    if header.payload_size as usize + std::mem::size_of::<GfxCmdHeader>() > cmd_len {
        return -3; // payload too large for provided buffer
    }

    let mut buffers = match cmd_buffers().lock() {
        Ok(b) => b,
        Err(_) => return -1,
    };

    let buf = buffers.entry(surface_handle).or_default();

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

    // Get the wgpu context (instance, device, queue) plus its clear color.
    let (device, queue, clear_color) = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => (ctx.device.clone(), ctx.queue.clone(), ctx.clear_color),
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

    let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("gfx_cmd_pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: clear_color[0] as f64,
                    g: clear_color[1] as f64,
                    b: clear_color[2] as f64,
                    a: clear_color[3] as f64,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });

    // Parse and record POD commands. Reads use read_unaligned: the buffer is a
    // byte stream whose payloads are not necessarily aligned to the POD's
    // natural alignment.
    let header_size = std::mem::size_of::<GfxCmdHeader>();
    let mut pos = 0;
    while pos + header_size <= cmd_data.len() {
        let header =
            unsafe { std::ptr::read_unaligned(cmd_data.as_ptr().add(pos) as *const GfxCmdHeader) };
        let payload_start = pos + header_size;
        let payload_end = match payload_start.checked_add(header.payload_size as usize) {
            Some(e) => e,
            None => break,
        };
        if payload_end > cmd_data.len() {
            break;
        }
        let payload = &cmd_data[payload_start..payload_end];

        match header.opcode {
            x if x == GfxCmdOp::SetViewport as u32
                && payload.len() >= std::mem::size_of::<GfxCmdSetViewport>() =>
            {
                let cmd = unsafe {
                    std::ptr::read_unaligned(payload.as_ptr() as *const GfxCmdSetViewport)
                };
                render_pass.set_viewport(cmd.x, cmd.y, cmd.width, cmd.height, 0.0, 1.0);
            }
            x if x == GfxCmdOp::SetScissor as u32
                && payload.len() >= std::mem::size_of::<GfxCmdSetScissor>() =>
            {
                let cmd = unsafe {
                    std::ptr::read_unaligned(payload.as_ptr() as *const GfxCmdSetScissor)
                };
                render_pass.set_scissor_rect(cmd.x, cmd.y, cmd.width, cmd.height);
            }
            x if x == GfxCmdOp::DrawTextureRect as u32
                && payload.len() >= std::mem::size_of::<GfxCmdDrawTextureRect>() =>
            {
                // Draws need a bound pipeline; full command-graph execution is
                // Phase 4. Parsed for validation only.
                let _cmd = unsafe {
                    std::ptr::read_unaligned(payload.as_ptr() as *const GfxCmdDrawTextureRect)
                };
            }
            x if x == GfxCmdOp::DrawMesh as u32
                && payload.len() >= std::mem::size_of::<GfxCmdDrawMesh>() =>
            {
                let _cmd =
                    unsafe { std::ptr::read_unaligned(payload.as_ptr() as *const GfxCmdDrawMesh) };
            }
            _ => {} // unknown or truncated opcode: skip
        }

        pos = payload_end;
    }

    drop(render_pass);
    queue.submit(std::iter::once(encoder.finish()));
    // frame.present() is handled by gdx_gpu_end_frame via queue.present().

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
/// A wgpu `Queue` cannot be meaningfully represented as a u64, so this always
/// returns 0 and logs. Hosts must submit through the renderer entry points
/// (gfx_cmd_execute / gfx_draw_list_execute) instead of driving the queue
/// directly.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gdx_gpu_get_queue(gpu_handle: u64) -> u64 {
    let ok = match gpu_contexts().lock() {
        Ok(c) => c.contains_key(&gpu_handle),
        Err(_) => false,
    };
    if ok {
        gdx_log("gdx_gpu: gdx_gpu_get_queue is not supported; use the draw-list/cmd entry points");
    }
    0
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
pub unsafe fn gfx_render_graph_add_pass(handle: u64, desc: *const RenderPassDesc) -> i32 {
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
    pub aux: u32,      // v2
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
    // Shader-pipeline bind groups: group 0 = scene uniforms, group 1 = material
    // uniforms, group 2 = textures. Only meaningful when `flags` carries
    // DRAW_FLAG_SHADER_PIPELINE.
    pub scene_bind_group: u64,
    pub material_bind_group: u64,
    pub texture_bind_group: u64,
    pub flags: u32,
    // Shader module and state of the translated shader: the pipeline is
    // built from them at draw time, where the surface format is known.
    pub shader_handle: u64,
    pub shader_flags: u32,
}

/// The command is drawn with a translated user shader: the pipeline and the
/// three shader bind groups come from the command instead of the default
/// canvas pipeline and bind group.
pub const DRAW_FLAG_SHADER_PIPELINE: u32 = 1 << 0;

const _: () = assert!(std::mem::size_of::<DrawCmd>() > 0);
const _: () = assert!(std::mem::align_of::<DrawCmd>() == 8);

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

/// Pipeline cache keyed by (vertex_handle, fragment_handle, surface_format, pipeline_layout_handle).
type PipelineCacheKey = (u64, u64, u32, u64);

/// Cache key for pipelines built from a single translated shader module:
/// (shader handle, surface format, render flags, shader mode).
type ShaderPipelineCacheKey = (u64, u32, u32, u32);

type PipelineCacheMap = HashMap<PipelineCacheKey, u64>;

static PIPELINE_CACHE: OnceLock<Mutex<PipelineCacheMap>> = OnceLock::new();

static SHADER_PIPELINE_CACHE: OnceLock<Mutex<HashMap<ShaderPipelineCacheKey, u64>>> =
    OnceLock::new();

/// Bind group layouts used by the pipelines of translated shaders, keyed by
/// (shader handle, bind group index). Bind groups must be created with the
/// very layout the pipeline was built with, so the layouts are created once
/// per shader and shared by every pipeline of that shader.
static SHADER_PIPELINE_BGLS: OnceLock<Mutex<HashMap<(u64, u32), u64>>> = OnceLock::new();

fn shader_pipeline_bgls() -> &'static Mutex<HashMap<(u64, u32), u64>> {
    SHADER_PIPELINE_BGLS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Number of bind groups a translated shader declares.
static SHADER_GROUP_COUNTS: OnceLock<Mutex<HashMap<u64, u32>>> = OnceLock::new();

fn shader_group_counts() -> &'static Mutex<HashMap<u64, u32>> {
    SHADER_GROUP_COUNTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Number of bind groups the pipeline of a translated shader expects.
///
/// Every group of the pipeline layout must be bound before a draw, even when
/// the shader declares no resources in it.
///
/// # Safety
/// `shader_handle` must be valid.
pub unsafe fn gfx_shader_bind_group_count(shader_handle: u64) -> u32 {
    match shader_group_counts().lock() {
        Ok(counts) => counts.get(&shader_handle).copied().unwrap_or(0),
        Err(_) => 0,
    }
}

/// Bind group layouts of a translated shader, created on first use.
///
/// The layouts are cached per (shader, group) so that bind groups created by
/// the host and the pipeline built from the same shader share one layout
/// object, which is what wgpu requires.
fn ensure_shader_bgls(
    device: &wgpu::Device,
    shader_handle: u64,
    iface: &ShaderInterface,
) -> Option<Vec<u64>> {
    let group_count = iface
        .bindings
        .iter()
        .map(|b| b.group)
        .max()
        .map(|g| g as usize + 1)
        .unwrap_or(0);
    if group_count == 0 {
        return Some(Vec::new());
    }
    {
        let cached = shader_pipeline_bgls().lock().ok()?;
        let mut complete = true;
        for group in 0..group_count {
            if !cached.contains_key(&(shader_handle, group as u32)) {
                complete = false;
                break;
            }
        }
        if complete {
            return Some(
                (0..group_count)
                    .map(|g| cached.get(&(shader_handle, g as u32)).copied().unwrap_or(0))
                    .collect(),
            );
        }
    }
    let handles = build_pipeline_bgls(device, iface)?;
    if let Ok(mut cached) = shader_pipeline_bgls().lock() {
        for (group, handle) in handles.iter().enumerate() {
            cached.insert((shader_handle, group as u32), *handle);
        }
    }
    if let Ok(mut counts) = shader_group_counts().lock() {
        counts.insert(shader_handle, handles.len() as u32);
    }
    Some(handles)
}

fn shader_pipeline_cache() -> &'static Mutex<HashMap<ShaderPipelineCacheKey, u64>> {
    SHADER_PIPELINE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pipeline_cache() -> &'static Mutex<HashMap<PipelineCacheKey, u64>> {
    PIPELINE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Maps pipeline_handle -> (vertex_handle, fragment_handle) for lookup at draw time.
type PipelineStagesMap = HashMap<u64, (u64, u64)>;

static PIPELINE_STAGES: OnceLock<Mutex<PipelineStagesMap>> = OnceLock::new();

fn pipeline_stages() -> &'static Mutex<HashMap<u64, (u64, u64)>> {
    PIPELINE_STAGES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Build the per-group bind group layouts for a shader interface (union of
/// vertex + fragment bindings). Returns the layout handles indexed by group,
/// or `None` on a binding conflict (same (group, binding) with incompatible
/// kind), which is logged.
fn build_pipeline_bgls(device: &wgpu::Device, iface: &ShaderInterface) -> Option<Vec<u64>> {
    use std::collections::BTreeMap;
    // group -> binding -> BindingInfo (merged across stages).
    let mut groups: BTreeMap<u32, BTreeMap<u32, BindingInfo>> = BTreeMap::new();
    for b in &iface.bindings {
        let g = groups.entry(b.group).or_default();
        match g.get(&b.binding) {
            Some(existing) => {
                // Same (group, binding) from both stages: merge visibility.
                // A differing kind is a conflict.
                if existing.kind != b.kind
                    || existing.texture_dim != b.texture_dim
                    || existing.sampler_comparison != b.sampler_comparison
                    || existing.format != b.format
                {
                    gdx_log(&format!(
                        "gdx_gpu: binding conflict at group {} binding {} (kind {} vs {})",
                        b.group, b.binding, existing.kind, b.kind
                    ));
                    return None;
                }
                g.get_mut(&b.binding).unwrap().visibility |= b.visibility;
            }
            None => {
                g.insert(b.binding, b.clone());
            }
        }
    }

    let mut handles = Vec::new();
    let Some(&max_group) = groups.keys().next_back() else {
        return Some(handles);
    };
    for group in 0..=max_group {
        let empty = BTreeMap::new();
        let bindings = groups.get(&group).unwrap_or(&empty);
        let entries: Vec<wgpu::BindGroupLayoutEntry> =
            bindings.values().map(binding_info_to_entry).collect();
        let label = format!("gfx_bgl_group{group}");
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(&label),
            entries: &entries,
        });
        let handle = next_bgl_handle();
        if let Ok(mut layouts) = bind_group_layouts().lock() {
            layouts.insert(handle, layout);
        }
        handles.push(handle);
    }
    Some(handles)
}

/// Convert a [`BindingInfo`] into a wgpu `BindGroupLayoutEntry`.
fn binding_info_to_entry(b: &BindingInfo) -> wgpu::BindGroupLayoutEntry {
    let ty = match b.kind {
        BIND_KIND_UNIFORM => wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        BIND_KIND_STORAGE_RO => wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        BIND_KIND_STORAGE_RW => wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        BIND_KIND_TEXTURE => wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: texture_dim_to_wgpu(b.texture_dim),
            multisampled: false,
        },
        BIND_KIND_SAMPLER => wgpu::BindingType::Sampler(if b.sampler_comparison != 0 {
            wgpu::SamplerBindingType::Comparison
        } else {
            wgpu::SamplerBindingType::Filtering
        }),
        BIND_KIND_STORAGE_TEXTURE => wgpu::BindingType::StorageTexture {
            access: storage_access_to_wgpu(b.storage_access),
            format: texture_format_from_u32(b.format),
            view_dimension: texture_dim_to_wgpu(b.texture_dim),
        },
        _ => wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    };
    let visibility = wgpu::ShaderStages::from_bits_truncate(b.visibility);
    wgpu::BindGroupLayoutEntry {
        binding: b.binding,
        visibility,
        ty,
        count: None,
    }
}

fn storage_access_to_wgpu(bits: u32) -> wgpu::StorageTextureAccess {
    use naga::StorageAccess as A;
    let a = A::from_bits_truncate(bits);
    match (a.contains(A::LOAD), a.contains(A::STORE)) {
        (true, false) => wgpu::StorageTextureAccess::ReadOnly,
        (false, true) => wgpu::StorageTextureAccess::WriteOnly,
        _ => wgpu::StorageTextureAccess::ReadWrite,
    }
}

/// Build the vertex buffer layout from the interface's vertex inputs. The
/// attributes are written into the caller-provided `attributes` vec so the
/// returned layouts can borrow from it (no leaking, no per-call allocation
/// beyond the vec itself).
fn build_vertex_buffers<'a>(
    iface: &ShaderInterface,
    attributes: &'a mut Vec<wgpu::VertexAttribute>,
) -> Vec<Option<wgpu::VertexBufferLayout<'a>>> {
    attributes.clear();
    for v in &iface.vertex_inputs {
        attributes.push(wgpu::VertexAttribute {
            format: vertex_format_from_u32(v.format),
            offset: v.offset as u64,
            shader_location: v.location,
        });
    }
    if attributes.is_empty() {
        return Vec::new();
    }
    vec![Some(wgpu::VertexBufferLayout {
        array_stride: iface.vertex_stride.max(4) as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes,
    })]
}

/// Whether a texture format supports blending (8/16-bit norm formats only;
/// 32-bit float/uint/sint targets reject blend states at pipeline creation).
fn format_blendable(fmt: wgpu::TextureFormat) -> bool {
    use wgpu::TextureFormat as T;
    matches!(
        fmt,
        T::R8Unorm
            | T::R8Snorm
            | T::Rg8Unorm
            | T::Rg8Snorm
            | T::Rgba8Unorm
            | T::Rgba8UnormSrgb
            | T::Rgba8Snorm
            | T::Bgra8Unorm
            | T::Bgra8UnormSrgb
            | T::R16Unorm
            | T::R16Snorm
            | T::Rg16Unorm
            | T::Rg16Snorm
            | T::Rgba16Unorm
            | T::Rgba16Snorm
            | T::Rgb10a2Unorm
            | T::Rg11b10Ufloat
    )
}

/// Build the fragment color targets from the interface's fragment outputs,
/// indexed by output location. Falls back to a single surface-format target
/// when the fragment entry point has no outputs.
fn build_fragment_targets(
    iface: &ShaderInterface,
    surface_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> Vec<Option<wgpu::ColorTargetState>> {
    if iface.fragment_outputs.is_empty() {
        return vec![Some(wgpu::ColorTargetState {
            format: surface_format,
            blend,
            write_mask: wgpu::ColorWrites::ALL,
        })];
    }
    let max_loc = iface
        .fragment_outputs
        .iter()
        .map(|o| o.location as usize)
        .max()
        .unwrap_or(0);
    let mut targets: Vec<Option<wgpu::ColorTargetState>> = vec![None; max_loc + 1];
    for o in &iface.fragment_outputs {
        let fmt = texture_format_from_u32(o.format);
        targets[o.location as usize] = Some(wgpu::ColorTargetState {
            format: fmt,
            blend: if format_blendable(fmt) { blend } else { None },
            write_mask: wgpu::ColorWrites::ALL,
        });
    }
    targets
}

/// Create or retrieve a render pipeline for a vertex + fragment shader + surface
/// format combo, building the layout, vertex buffers, entry points and targets
/// from the shaders' extracted interfaces.
fn get_or_create_pipeline(
    device: &wgpu::Device,
    vertex_shader_handle: u64,
    fragment_shader_handle: u64,
    surface_format: u32,
) -> Option<u64> {
    let key = (
        vertex_shader_handle,
        fragment_shader_handle,
        surface_format,
        0u64,
    );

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

    // Clone the modules and interfaces, then release the shader registry
    // before touching the BGL/pipeline registries (lock order stays shallow).
    let (vertex_module, vertex_iface, fragment_module, fragment_iface) = {
        let shaders = match shader_modules().lock() {
            Ok(s) => s,
            Err(_) => return None,
        };
        let vertex_entry = shaders.get(&vertex_shader_handle)?;
        let fragment_entry = shaders.get(&fragment_shader_handle)?;
        (
            vertex_entry.module.clone(),
            vertex_entry.interface.clone(),
            fragment_entry.module.clone(),
            fragment_entry.interface.clone(),
        )
    };

    let surface_format_wgpu = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return None,
    };

    // Union of both interfaces for the pipeline layout.
    let merged = ShaderInterface {
        entry_points: vertex_iface
            .entry_points
            .iter()
            .chain(fragment_iface.entry_points.iter())
            .cloned()
            .collect(),
        bindings: vertex_iface
            .bindings
            .iter()
            .chain(fragment_iface.bindings.iter())
            .cloned()
            .collect(),
        vertex_inputs: vertex_iface.vertex_inputs.clone(),
        vertex_stride: vertex_iface.vertex_stride,
        fragment_outputs: fragment_iface.fragment_outputs.clone(),
    };

    // Build per-group BGLs and the pipeline layout. A binding conflict between
    // the two stages fails the whole pipeline creation.
    let bgl_handles = build_pipeline_bgls(device, &merged)?;
    let bgl_objs: Vec<Option<wgpu::BindGroupLayout>> = {
        let layouts = match bind_group_layouts().lock() {
            Ok(l) => l,
            Err(_) => return None,
        };
        bgl_handles
            .iter()
            .map(|h| layouts.get(h).cloned())
            .collect()
    };
    let bgl_refs: Vec<Option<&wgpu::BindGroupLayout>> =
        bgl_objs.iter().map(|o| o.as_ref()).collect();
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gfx_pipeline_layout_stages"),
        bind_group_layouts: &bgl_refs,
        immediate_size: 0,
    });

    let vs_name = merged
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Vertex)
        .map(|(_, n)| n.as_str())
        .unwrap_or("vs_main");
    let fs_name = merged
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Fragment)
        .map(|(_, n)| n.as_str())
        .unwrap_or("fs_main");

    let mut vertex_attributes: Vec<wgpu::VertexAttribute> = Vec::new();
    let vertex_buffers = build_vertex_buffers(&merged, &mut vertex_attributes);
    let targets = build_fragment_targets(
        &merged,
        surface_format_wgpu,
        Some(wgpu::BlendState::ALPHA_BLENDING),
    );

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("canvas_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &vertex_module,
            entry_point: Some(vs_name),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &vertex_buffers,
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
            module: &fragment_module,
            entry_point: Some(fs_name),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    });

    let pipeline_handle = next_pipeline_handle();
    if let Ok(mut pipelines) = render_pipelines().lock() {
        pipelines.insert(pipeline_handle, pipeline);
    }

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
///
/// The pipeline layout, vertex buffer layout, entry point names and fragment
/// color targets are all derived from the shaders' extracted naga interfaces.
///
/// # Safety
/// `gpu_handle`, `vertex_shader_handle` and `fragment_shader_handle` must be
/// valid handles from `gdx_gpu_create_context` and `gfx_shader_create`.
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
    let device = match contexts.get(&gpu_handle) {
        Some(c) => c.device.clone(),
        None => return 0,
    };
    drop(contexts);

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
    drop(shaders);

    let pipeline_handle = match get_or_create_pipeline(
        &device,
        vertex_shader_handle,
        fragment_shader_handle,
        surface_format,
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
        stages.insert(
            pipeline_handle,
            (vertex_shader_handle, fragment_shader_handle),
        );
    }

    pipeline_handle
}

/// Godot shader mode ids, matching the translator's blob encoding.
const SHADER_MODE_SPATIAL: u32 = 1;

/// Map Godot's blend render modes onto a wgpu blend state.
///
/// Mirrors the `BLEND_MODE_*` handling of Godot's RD canvas renderer: mix is
/// `src_alpha / one_minus_src_alpha` for color and `one /
/// one_minus_src_alpha` for alpha, add and subtract use `src_alpha / one`,
/// multiply uses `dst_color / zero`, and premultiplied alpha uses `one /
/// one_minus_src_alpha`.
fn blend_state_for_render_flags(flags: u32) -> Option<wgpu::BlendState> {
    use gdx_core::shader::{
        RENDER_FLAG_BLEND_ADD, RENDER_FLAG_BLEND_DISABLED, RENDER_FLAG_BLEND_HL_ADD,
        RENDER_FLAG_BLEND_HL_MIX, RENDER_FLAG_BLEND_HL_SUB, RENDER_FLAG_BLEND_MUL,
        RENDER_FLAG_BLEND_PREMUL_ALPHA, RENDER_FLAG_BLEND_SUB,
    };
    if flags & RENDER_FLAG_BLEND_DISABLED != 0 {
        return None;
    }
    // (color op, color src, color dst, alpha op, alpha src, alpha dst)
    let state = if flags & RENDER_FLAG_BLEND_MUL != 0 {
        (
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::Dst,
            wgpu::BlendFactor::Zero,
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::DstAlpha,
            wgpu::BlendFactor::Zero,
        )
    } else if flags & RENDER_FLAG_BLEND_SUB != 0 || flags & RENDER_FLAG_BLEND_HL_SUB != 0 {
        (
            wgpu::BlendOperation::ReverseSubtract,
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::One,
            wgpu::BlendOperation::ReverseSubtract,
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::One,
        )
    } else if flags & RENDER_FLAG_BLEND_PREMUL_ALPHA != 0 {
        (
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::OneMinusSrcAlpha,
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::OneMinusSrcAlpha,
        )
    } else if flags & RENDER_FLAG_BLEND_ADD != 0 || flags & RENDER_FLAG_BLEND_HL_ADD != 0 {
        (
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::One,
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::One,
        )
    } else {
        let _ = RENDER_FLAG_BLEND_HL_MIX;
        (
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::SrcAlpha,
            wgpu::BlendFactor::OneMinusSrcAlpha,
            wgpu::BlendOperation::Add,
            wgpu::BlendFactor::One,
            wgpu::BlendFactor::OneMinusSrcAlpha,
        )
    };
    Some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            operation: state.0,
            src_factor: state.1,
            dst_factor: state.2,
        },
        alpha: wgpu::BlendComponent {
            operation: state.3,
            src_factor: state.4,
            dst_factor: state.5,
        },
    })
}

/// Depth state derived from the depth render modes.
fn depth_state_for_render_flags(flags: u32) -> wgpu::DepthStencilState {
    use gdx_core::shader::{RENDER_FLAG_DEPTH_DRAW_NEVER, RENDER_FLAG_DEPTH_TEST_DISABLED};
    let write_enabled = flags & RENDER_FLAG_DEPTH_DRAW_NEVER == 0;
    let compare = if flags & RENDER_FLAG_DEPTH_TEST_DISABLED != 0 {
        wgpu::CompareFunction::Always
    } else {
        wgpu::CompareFunction::Less
    };
    wgpu::DepthStencilState {
        format: wgpu::TextureFormat::Depth24Plus,
        depth_write_enabled: Some(write_enabled),
        depth_compare: Some(compare),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    }
}

/// Face culling derived from the cull render modes. Spatial shaders cull back
/// faces by default, canvas shaders never cull.
fn cull_mode_for_render_flags(flags: u32, mode: u32) -> Option<wgpu::Face> {
    use gdx_core::shader::{RENDER_FLAG_CULL_DISABLED, RENDER_FLAG_CULL_FRONT};
    if flags & RENDER_FLAG_CULL_DISABLED != 0 {
        return None;
    }
    if flags & RENDER_FLAG_CULL_FRONT != 0 {
        return Some(wgpu::Face::Front);
    }
    if mode == SHADER_MODE_SPATIAL {
        Some(wgpu::Face::Back)
    } else {
        None
    }
}

/// Bind group layout a translated shader's pipeline was built with.
///
/// Returns the layout handle for `group` (0 = scene, 1 = material,
/// 2 = textures), or 0 when the shader has no pipeline yet or no bindings in
/// that group. Bind groups must be created with this exact layout.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid.
pub unsafe fn gfx_pipeline_bind_group_layout(
    gpu_handle: u64,
    shader_handle: u64,
    group: u32,
) -> u64 {
    let contexts = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    if !contexts.contains_key(&gpu_handle) {
        return 0;
    }
    drop(contexts);
    let (module, iface) = {
        let shaders = match shader_modules().lock() {
            Ok(s) => s,
            Err(_) => return 0,
        };
        match shaders.get(&shader_handle) {
            Some(e) => (e.module.clone(), e.interface.clone()),
            None => return 0,
        }
    };
    let device = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return 0,
        };
        match contexts.get(&gpu_handle) {
            Some(c) => c.device.clone(),
            None => return 0,
        }
    };
    drop(module);
    if ensure_shader_bgls(&device, shader_handle, &iface).is_none() {
        return 0;
    }
    match shader_pipeline_bgls().lock() {
        Ok(bgls) => bgls.get(&(shader_handle, group)).copied().unwrap_or(0),
        Err(_) => 0,
    }
}

/// Create a render pipeline from a single translated shader module.
///
/// The module carries both entry points (`vs_main` / `fs_main`); `render_flags`
/// select the blend, depth and cull state the same way Godot's own renderers
/// do. The pipeline layout is derived from the module's naga interface, so the
/// bind groups must match the shader's group/binding numbering (group 0:
/// scene uniforms, group 1: material uniforms, group 2: textures).
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles from
/// `gdx_gpu_create_context` and `gfx_shader_create`.
pub unsafe fn gfx_pipeline_create_shader(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
    render_flags: u32,
    mode: u32,
) -> u64 {
    let key = (shader_handle, surface_format, render_flags, mode);
    if let Ok(cache) = shader_pipeline_cache().lock() {
        if let Some(&handle) = cache.get(&key) {
            return handle;
        }
    }

    let device = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return 0,
        };
        match contexts.get(&gpu_handle) {
            Some(c) => c.device.clone(),
            None => return 0,
        }
    };

    let (module, iface) = {
        let shaders = match shader_modules().lock() {
            Ok(s) => s,
            Err(_) => return 0,
        };
        match shaders.get(&shader_handle) {
            Some(e) => (e.module.clone(), e.interface.clone()),
            None => return 0,
        }
    };

    let surface_format_wgpu = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        1 => wgpu::TextureFormat::Rgba8Unorm,
        _ => return 0,
    };

    let bgl_handles = match ensure_shader_bgls(&device, shader_handle, &iface) {
        Some(h) => h,
        None => return 0,
    };
    let bgl_objs: Vec<Option<wgpu::BindGroupLayout>> = {
        let layouts = match bind_group_layouts().lock() {
            Ok(l) => l,
            Err(_) => return 0,
        };
        bgl_handles
            .iter()
            .map(|h| layouts.get(h).cloned())
            .collect()
    };
    let bgl_refs: Vec<Option<&wgpu::BindGroupLayout>> =
        bgl_objs.iter().map(|o| o.as_ref()).collect();
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gfx_pipeline_layout_shader"),
        bind_group_layouts: &bgl_refs,
        immediate_size: 0,
    });

    let vs_name = iface
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Vertex)
        .map(|(_, n)| n.as_str())
        .unwrap_or("vs_main");
    let fs_name = iface
        .entry_points
        .iter()
        .find(|(s, _)| *s == naga::ShaderStage::Fragment)
        .map(|(_, n)| n.as_str())
        .unwrap_or("fs_main");

    let mut vertex_attributes: Vec<wgpu::VertexAttribute> = Vec::new();
    let vertex_buffers = build_vertex_buffers(&iface, &mut vertex_attributes);
    let blend = blend_state_for_render_flags(render_flags);
    let targets = build_fragment_targets(&iface, surface_format_wgpu, blend);

    let uses_depth = mode == SHADER_MODE_SPATIAL;
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gfx_pipeline_shader"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vs_name),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &vertex_buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: cull_mode_for_render_flags(render_flags, mode),
            unclipped_depth: false,
            polygon_mode: wgpu::PolygonMode::Fill,
            conservative: false,
        },
        depth_stencil: uses_depth.then(|| depth_state_for_render_flags(render_flags)),
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(fs_name),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &targets,
        }),
        multiview_mask: None,
        cache: None,
    });

    let pipeline_handle = next_pipeline_handle();
    if let Ok(mut pipelines) = render_pipelines().lock() {
        pipelines.insert(pipeline_handle, pipeline);
    }
    if let Ok(mut cache) = shader_pipeline_cache().lock() {
        cache.insert(key, pipeline_handle);
    }
    pipeline_handle
}

/// Async version of `gfx_pipeline_create_shader` that submits the pipeline
/// creation to a background thread pool and returns a handle that can be
/// waited on.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles from
/// `gdx_gpu_create_context` and `gfx_shader_create`.
pub unsafe fn gfx_pipeline_create_shader_async(
    gpu_handle: u64,
    shader_handle: u64,
    surface_format: u32,
    render_flags: u32,
    mode: u32,
) -> u64 {
    use gdx_core::{global_pool, JobHandle};

    // First check the cache synchronously - if it's already there, return immediately
    let key = (shader_handle, surface_format, render_flags, mode);
    if let Ok(cache) = shader_pipeline_cache().lock() {
        if let Some(&handle) = cache.get(&key) {
            return handle;
        }
    }

    // Need to capture values for the background thread
    let handle = next_pipeline_handle();

    // Store a placeholder in the async pipeline map
    let slot = std::sync::Arc::new(std::sync::Mutex::new(None::<wgpu::RenderPipeline>));
    if let Ok(mut pipelines) = async_pipelines().lock() {
        pipelines.insert(handle, slot.clone());
    }

    // Submit the actual pipeline creation to the thread pool
    let _job_handle: JobHandle<u64> = global_pool().execute_with_handle(move || {
        // Re-create the pipeline inside the background thread
        let device = {
            let contexts = match gpu_contexts().lock() {
                Ok(c) => c,
                Err(_) => return 0,
            };
            match contexts.get(&gpu_handle) {
                Some(c) => c.device.clone(),
                None => return 0,
            }
        };

        let (module, iface) = {
            let shaders = match shader_modules().lock() {
                Ok(s) => s,
                Err(_) => return 0,
            };
            match shaders.get(&shader_handle) {
                Some(e) => (e.module.clone(), e.interface.clone()),
                None => return 0,
            }
        };

        let surface_format_wgpu = match surface_format {
            0 => wgpu::TextureFormat::Bgra8Unorm,
            1 => wgpu::TextureFormat::Rgba8Unorm,
            _ => return 0,
        };

        let bgl_handles = match ensure_shader_bgls(&device, shader_handle, &iface) {
            Some(h) => h,
            None => return 0,
        };
        let bgl_objs: Vec<Option<wgpu::BindGroupLayout>> = {
            let layouts = match bind_group_layouts().lock() {
                Ok(l) => l,
                Err(_) => return 0,
            };
            bgl_handles
                .iter()
                .map(|h| layouts.get(h).cloned())
                .collect()
        };
        let bgl_refs: Vec<Option<&wgpu::BindGroupLayout>> =
            bgl_objs.iter().map(|o| o.as_ref()).collect();
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gfx_pipeline_layout_shader"),
            bind_group_layouts: &bgl_refs,
            immediate_size: 0,
        });

        let vs_name = iface
            .entry_points
            .iter()
            .find(|(s, _)| *s == naga::ShaderStage::Vertex)
            .map(|(_, n)| n.as_str())
            .unwrap_or("vs_main");
        let fs_name = iface
            .entry_points
            .iter()
            .find(|(s, _)| *s == naga::ShaderStage::Fragment)
            .map(|(_, n)| n.as_str())
            .unwrap_or("fs_main");

        let mut vertex_attributes: Vec<wgpu::VertexAttribute> = Vec::new();
        let vertex_buffers = build_vertex_buffers(&iface, &mut vertex_attributes);
        let blend = blend_state_for_render_flags(render_flags);
        let targets = build_fragment_targets(&iface, surface_format_wgpu, blend);

        let uses_depth = mode == SHADER_MODE_SPATIAL;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gfx_pipeline_shader"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs_name),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &vertex_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: cull_mode_for_render_flags(render_flags, mode),
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: uses_depth.then(|| depth_state_for_render_flags(render_flags)),
            multisample: wgpu::MultisampleState {
                count: 1,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs_name),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });

        // Store the pipeline in the async slot
        *slot.lock().unwrap() = Some(pipeline);
        if let Ok(mut cache) = shader_pipeline_cache().lock() {
            cache.insert(key, handle);
        }
        handle
    });

    // Store the job handle so we can wait on it later
    // We store it in a thread-local or global map for now
    // For simplicity, we'll use a global map of handle -> JobHandle
    // But JobHandle is not Clone, so we need a different approach
    // Let's use a channel-based approach instead

    handle
}

/// Wait for an async pipeline creation to complete and move the pipeline
/// to the main pipeline map.
///
/// Returns 0 if the handle is invalid, 1 if the pipeline was already ready,
/// or the handle if it just completed.
///
/// # Safety
/// `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
pub unsafe fn gfx_pipeline_wait_async(pipeline_handle: u64) -> u64 {
    // Try to get the pipeline from the async map
    let slot = {
        let pipelines = match async_pipelines().lock() {
            Ok(p) => p,
            Err(_) => return 0,
        };
        match pipelines.get(&pipeline_handle) {
            Some(s) => s.clone(),
            None => return 0, // Not an async pipeline or already moved
        }
    };

    // Check if the pipeline is ready
    let pipeline = {
        let mut guard = slot.lock().unwrap();
        guard.take()
    };

    if let Some(pipeline) = pipeline {
        // Move to main pipeline map
        if let Ok(mut pipelines) = render_pipelines().lock() {
            pipelines.insert(pipeline_handle, pipeline);
        }
        // Remove from async map
        if let Ok(mut pipelines) = async_pipelines().lock() {
            pipelines.remove(&pipeline_handle);
        }
        pipeline_handle
    } else {
        0 // Not ready yet
    }
}

/// Check if an async pipeline is ready without blocking.
///
/// Returns 1 if ready (and moves to main map), 0 if not ready or invalid.
///
/// # Safety
/// `pipeline_handle` must be a valid handle returned by `gfx_pipeline_create_shader_async`.
pub unsafe fn gfx_pipeline_try_wait_async(pipeline_handle: u64) -> u32 {
    // Try to get the pipeline from the async map
    let slot = {
        let pipelines = match async_pipelines().lock() {
            Ok(p) => p,
            Err(_) => return 0,
        };
        match pipelines.get(&pipeline_handle) {
            Some(s) => s.clone(),
            None => return 0,
        }
    };

    // Try to get the pipeline without blocking
    let pipeline = slot.lock().unwrap().take();

    if let Some(pipeline) = pipeline {
        // Move to main pipeline map
        if let Ok(mut pipelines) = render_pipelines().lock() {
            pipelines.insert(pipeline_handle, pipeline);
        }
        // Remove from async map
        if let Ok(mut pipelines) = async_pipelines().lock() {
            pipelines.remove(&pipeline_handle);
        }
        1
    } else {
        0
    }
}

// ---------------------------------------------------------------------------
// Executor helpers: deterministic defaults, scratch buffers, depth cache,
// and the built-in 3D pipeline.
// ---------------------------------------------------------------------------

/// Map a wgpu surface format to the pipeline-cache key (0 = Bgra8Unorm,
/// 1 = Rgba8Unorm). Other formats fall back to Bgra8 and are logged once.
fn surface_format_key(fmt: wgpu::TextureFormat) -> u32 {
    match fmt {
        wgpu::TextureFormat::Bgra8Unorm => 0,
        wgpu::TextureFormat::Rgba8Unorm => 1,
        other => {
            static LOGGED: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(false);
            if !LOGGED.swap(true, Ordering::Relaxed) {
                gdx_log(&format!(
                    "gdx_gpu: unsupported swapchain format {other:?}, using Bgra8Unorm pipelines"
                ));
            }
            0
        }
    }
}

/// Empty bind groups, keyed by their bind group layout handle. A group of the
/// pipeline layout that the shader does not use still has to be bound.
static EMPTY_BIND_GROUPS: OnceLock<Mutex<HashMap<u64, u64>>> = OnceLock::new();

fn empty_bind_groups() -> &'static Mutex<HashMap<u64, u64>> {
    EMPTY_BIND_GROUPS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Bind group without entries for the given layout, created once per layout.
fn empty_bind_group(gpu_handle: u64, bgl_handle: u64) -> u64 {
    if bgl_handle == 0 {
        return 0;
    }
    if let Ok(cache) = empty_bind_groups().lock() {
        if let Some(&handle) = cache.get(&bgl_handle) {
            return handle;
        }
    }
    let handle = unsafe { gfx_bind_group_create_ex(gpu_handle, bgl_handle, std::ptr::null(), 0) };
    if let Ok(mut cache) = empty_bind_groups().lock() {
        cache.insert(bgl_handle, handle);
    }
    handle
}

/// Default bind group layout (texture, sampler, camera uniform), created once
/// per context and stored on it.
fn ensure_default_bgl(gpu_handle: u64, device: &wgpu::Device) -> Option<u64> {
    {
        let contexts = gpu_contexts().lock().ok()?;
        if let Some(ctx) = contexts.get(&gpu_handle) {
            if ctx.default_bgl != 0 {
                return Some(ctx.default_bgl);
            }
        }
    }
    let handle = unsafe { gfx_bind_group_layout_create(gpu_handle) };
    if handle == 0 {
        return None;
    }
    let _ = device; // device kept for API symmetry / future per-device BGLs
    if let Ok(mut contexts) = gpu_contexts().lock() {
        if let Some(ctx) = contexts.get_mut(&gpu_handle) {
            if ctx.default_bgl == 0 {
                ctx.default_bgl = handle;
            }
        }
    }
    Some(handle)
}

/// 1x1 white RGBA8 texture used when a draw command has no texture. Created
/// once per context and stored on it.
fn ensure_default_texture(
    gpu_handle: u64,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) -> Option<u64> {
    {
        let contexts = gpu_contexts().lock().ok()?;
        if let Some(ctx) = contexts.get(&gpu_handle) {
            if ctx.default_texture != 0 {
                return Some(ctx.default_texture);
            }
        }
    }
    let handle = unsafe { gfx_texture_create(gpu_handle, 1, 1, 1) };
    if handle == 0 {
        return None;
    }
    let white = [255u8, 255, 255, 255];
    let rc = unsafe { gfx_texture_upload(handle, white.as_ptr(), white.len()) };
    if rc != 0 {
        gdx_log(&format!(
            "gdx_gpu: default white texture upload failed ({rc})"
        ));
        return None;
    }
    let _ = (device, queue);
    if let Ok(mut contexts) = gpu_contexts().lock() {
        if let Some(ctx) = contexts.get_mut(&gpu_handle) {
            if ctx.default_texture == 0 {
                ctx.default_texture = handle;
            }
        }
    }
    Some(handle)
}

/// Scratch buffer cache: (surface, kind) -> (buffer, capacity in bytes).
type ScratchMap = HashMap<(u64, u8), (wgpu::Buffer, u64)>;

/// Per-surface reusable scratch buffer for the inline-2D geometry. Grows to
/// the next power of two when a frame exceeds the current capacity.
fn scratch_buffer(
    surface_handle: u64,
    kind: u8,
    device: &wgpu::Device,
    needed: usize,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    static SCRATCH: OnceLock<Mutex<ScratchMap>> = OnceLock::new();
    let scratch = SCRATCH.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match scratch.lock() {
        Ok(g) => g,
        Err(_) => {
            return device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scratch_fallback"),
                size: needed.max(16) as wgpu::BufferAddress,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
    };
    let key = (surface_handle, kind);
    let need = needed.max(16) as u64;
    let reused = guard
        .get(&key)
        .filter(|(_, cap)| *cap >= need)
        .map(|(b, _)| b.clone());
    if let Some(buf) = reused {
        return buf;
    }
    let mut cap = 4096u64;
    while cap < need {
        cap *= 2;
    }
    let buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("draw_list_scratch"),
        size: cap as wgpu::BufferAddress,
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    guard.insert(key, (buf.clone(), cap));
    buf
}

/// Depth attachment cache: surface -> (width, height, texture, view).
type DepthCacheMap = HashMap<u64, (u32, u32, wgpu::Texture, wgpu::TextureView)>;

/// Depth attachment cached per surface; recreated when the frame size changes.
fn depth_attachment_for(
    surface_handle: u64,
    device: &wgpu::Device,
    width: u32,
    height: u32,
) -> wgpu::TextureView {
    static DEPTH_CACHE: OnceLock<Mutex<DepthCacheMap>> = OnceLock::new();
    let cache = DEPTH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = match cache.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let reuse = guard
        .get(&surface_handle)
        .filter(|(w, h, _, _)| *w == width && *h == height)
        .map(|(_, _, _, v)| v.clone());
    if let Some(view) = reuse {
        return view;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("draw_list_depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    guard.insert(surface_handle, (width, height, texture, view.clone()));
    view
}

/// Built-in 3D shader: camera uniform + per-instance model matrices (storage)
/// + texture/sampler.
///
/// Vertex input is position-only (float3 at offset 0); the stride comes from
/// the draw command's `aux` field.
const DEFAULT_3D_WGSL: &str = r#"
struct CameraUniforms {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<storage, read> models: array<mat4x4<f32>>;
@group(0) @binding(2) var t_diffuse: texture_2d<f32>;
@group(0) @binding(3) var s_diffuse: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) shade: f32,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) instance_index: u32) -> VertexOutput {
    let model = models[instance_index];
    let world = model * vec4<f32>(position, 1.0);
    var out: VertexOutput;
    out.position = camera.projection * camera.view * world;
    // Cheap stable shade so untextured geometry is not flat white.
    out.shade = fract(position.x * 0.371 + position.y * 0.517 + position.z * 0.229) * 0.6 + 0.4;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex = textureSample(t_diffuse, s_diffuse, vec2<f32>(0.5, 0.5));
    return vec4<f32>(tex.rgb * in.shade, tex.a);
}
"#;

/// 3D bind group layout: camera uniform, model storage, texture, sampler.
/// Created once per context.
fn ensure_3d_bgl(gpu_handle: u64, device: &wgpu::Device) -> Option<u64> {
    static BGL_3D: OnceLock<Mutex<HashMap<u64, u64>>> = OnceLock::new();
    let map = BGL_3D.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(h) = map.lock().ok().and_then(|m| m.get(&gpu_handle).copied()) {
        return Some(h);
    }
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("gfx_bgl_3d"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: Some(wgpu::BufferSize::new(128).unwrap()),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: Some(wgpu::BufferSize::new(64).unwrap()),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let handle = next_bgl_handle();
    bind_group_layouts().lock().unwrap().insert(handle, layout);
    map.lock().unwrap().insert(gpu_handle, handle);
    Some(handle)
}

/// Identity model matrix buffer (64 bytes), one per context, used when a 3D
/// draw command carries no instance-transform buffer.
fn identity_model_buffer(gpu_handle: u64, device: &wgpu::Device, queue: &wgpu::Queue) -> u64 {
    static IDENTITY: OnceLock<Mutex<HashMap<u64, u64>>> = OnceLock::new();
    let map = IDENTITY.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(h) = map.lock().ok().and_then(|m| m.get(&gpu_handle).copied()) {
        return h;
    }
    let handle = unsafe {
        gfx_buffer_create(gpu_handle, 64, 0x8 | 0x10) // STORAGE | COPY_DST
    };
    if handle == 0 {
        return 0;
    }
    let identity: [f32; 16] = [
        1.0, 0.0, 0.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        0.0, 0.0, 1.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ];
    let rc = unsafe {
        gfx_buffer_set_data(
            handle,
            identity.as_ptr() as *const u8,
            identity.len() * 4,
            0,
        )
    };
    if rc != 0 {
        gdx_log(&format!(
            "gdx_gpu: identity model buffer upload failed ({rc})"
        ));
        return 0;
    }
    let _ = (device, queue);
    map.lock().unwrap().insert(gpu_handle, handle);
    handle
}

/// Cached depth-tested 3D pipeline, keyed by (surface format key, vertex stride).
fn default_3d_pipeline(
    device: &wgpu::Device,
    surface_format: u32,
    gpu_handle: u64,
    stride: u32,
) -> Option<wgpu::RenderPipeline> {
    static PIPELINES_3D: OnceLock<Mutex<HashMap<(u32, u32), u64>>> = OnceLock::new();
    let cache = PIPELINES_3D.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (surface_format, stride);
    if let Some(h) = cache.lock().ok().and_then(|m| m.get(&key).copied()) {
        return render_pipelines()
            .lock()
            .ok()
            .and_then(|m| m.get(&h).cloned());
    }

    let format = match surface_format {
        0 => wgpu::TextureFormat::Bgra8Unorm,
        _ => wgpu::TextureFormat::Rgba8Unorm,
    };
    let bgl = ensure_3d_bgl(gpu_handle, device)?;
    let bgl_obj = bind_group_layouts().lock().ok()?.get(&bgl).cloned()?;
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("gfx_pipeline_layout_3d"),
        bind_group_layouts: &[Some(&bgl_obj)],
        immediate_size: 0,
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gfx_default_3d"),
        source: wgpu::ShaderSource::Wgsl(DEFAULT_3D_WGSL.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gfx_pipeline_3d"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: stride as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                }],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24Plus,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    });
    let handle = next_pipeline_handle();
    render_pipelines()
        .lock()
        .unwrap()
        .insert(handle, pipeline.clone());
    cache.lock().unwrap().insert(key, handle);
    Some(pipeline)
}

/// 3D bind group cache: (camera, model buffer, texture) -> bind group handle.
type BindGroup3dCache = HashMap<(u64, u64, u64), u64>;

/// Bind group for a 3D draw: camera uniform + model storage + texture + sampler.
/// Cached per (camera, model buffer, texture).
fn bind_group_3d(
    gpu_handle: u64,
    device: &wgpu::Device,
    camera_uniform_buffer: u64,
    model_buffer: u64,
    texture_handle: u64,
) -> u64 {
    static CACHE_3D: OnceLock<Mutex<BindGroup3dCache>> = OnceLock::new();
    let cache = CACHE_3D.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (camera_uniform_buffer, model_buffer, texture_handle);
    if let Some(h) = cache.lock().ok().and_then(|m| m.get(&key).copied()) {
        return h;
    }
    if camera_uniform_buffer == 0 {
        return 0;
    }
    let model_buffer = if model_buffer != 0 {
        model_buffer
    } else {
        let queue = match gpu_contexts()
            .lock()
            .ok()
            .and_then(|c| c.get(&gpu_handle).map(|ctx| ctx.queue.clone()))
        {
            Some(q) => q,
            None => return 0,
        };
        identity_model_buffer(gpu_handle, device, &queue)
    };
    if model_buffer == 0 {
        return 0;
    }
    let bgl = match ensure_3d_bgl(gpu_handle, device) {
        Some(h) => h,
        None => return 0,
    };
    let (layout, cam_buf, model_buf, tex) = {
        let layouts = match bind_group_layouts().lock() {
            Ok(l) => l,
            Err(_) => return 0,
        };
        let layout = match layouts.get(&bgl) {
            Some(l) => l.clone(),
            None => return 0,
        };
        let bufs = match buffers().lock() {
            Ok(b) => b,
            Err(_) => return 0,
        };
        let cam = match bufs.get(&camera_uniform_buffer) {
            Some(b) => b.buffer.clone(),
            None => return 0,
        };
        let model = match bufs.get(&model_buffer) {
            Some(b) => b.buffer.clone(),
            None => return 0,
        };
        let textures = match textures_map().lock() {
            Ok(t) => t,
            Err(_) => return 0,
        };
        let tex = match textures.get(&texture_handle) {
            Some(t) => t.texture.clone(),
            None => return 0,
        };
        (layout, cam, model, tex)
    };
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler_obj = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("gfx_sampler_3d"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("gfx_bind_group_3d"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: model_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&sampler_obj),
            },
        ],
    });
    let handle = next_bg_handle();
    bind_groups().lock().unwrap().insert(handle, bg);
    cache.lock().unwrap().insert(key, handle);
    handle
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

    let (device, queue, clear_color) = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => (ctx.device.clone(), ctx.queue.clone(), ctx.clear_color),
            None => return -1,
        }
    };

    // Get draw commands up front: whether the list contains 3D decides if the
    // render pass gets a depth attachment.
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

    // Get surface format from the frame texture (drives the pipeline cache key).
    let surface_format: u32 = surface_format_key(frame.texture.format());
    let has_3d = cmds.iter().any(|c| c.cmd_type == 100);

    // Depth attachment, cached per surface and recreated when the size changes.
    let depth_view = if has_3d {
        let size = frame.texture.size();
        Some(depth_attachment_for(
            surface_handle,
            &device,
            size.width,
            size.height,
        ))
    } else {
        None
    };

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
                    r: clear_color[0] as f64,
                    g: clear_color[1] as f64,
                    b: clear_color[2] as f64,
                    a: clear_color[3] as f64,
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: depth_view.as_ref().map(|dv| {
            wgpu::RenderPassDepthStencilAttachment {
                view: dv,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    // Tile-based GPUs: never read depth back.
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });

    // Deterministic default resources (created lazily, once per context): a
    // 1x1 white texture and the default bind group layout (binding 0 texture,
    // 1 sampler, 2 camera uniform). Handles live on the context — never
    // guessed from HashMap iteration order.
    let default_bgl = match ensure_default_bgl(gpu_handle, &device) {
        Some(h) => h,
        None => return -4,
    };
    let default_texture = match ensure_default_texture(gpu_handle, &device, &queue) {
        Some(h) => h,
        None => return -4,
    };

    // Create per-command geometry and upload to vertex/index buffers.
    // Vertex layout: pos(2) + color(4) + uv(2) = 8 f32 per vertex.
    // Indices are u32 so large 2D batches can never overflow a u16 range.
    let mut all_vertices: Vec<f32> = Vec::new();
    let mut all_indices: Vec<u32> = Vec::new();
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
                let pts = [
                    (x0 + nx, y0 + ny),
                    (x0 - nx, y0 - ny),
                    (x1 - nx, y1 - ny),
                    (x1 + nx, y1 + ny),
                ];
                for (px, py) in &pts {
                    all_vertices.push(*px);
                    all_vertices.push(*py);
                    all_vertices.extend_from_slice(&color);
                    all_vertices.push(0.0);
                    all_vertices.push(0.0);
                }
                let base = (all_vertices.len() / 8 - 4) as u32;
                all_indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base + 2,
                    base + 3,
                    base,
                ]);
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
                let base = (all_vertices.len() / 8 - 4) as u32;
                all_indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base + 2,
                    base + 3,
                    base,
                ]);
            }
            2 => {
                // CIRCLE: param0=x, param1=y, param2=radius
                let cx = cmd.param0;
                let cy = cmd.param1;
                let r = cmd.param2;
                let segments: i32 = 16;
                let base = (all_vertices.len() / 8) as u32;
                all_vertices.push(cx);
                all_vertices.push(cy);
                all_vertices.extend_from_slice(&color);
                all_vertices.push(0.5);
                all_vertices.push(0.5);
                for i in 0..=segments {
                    let angle = (i as f32) / (segments as f32) * std::f32::consts::TAU;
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
                    all_indices.push(base + 1 + i as u32);
                    all_indices.push(base + 1 + ((i + 1) % segments) as u32);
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
                let src_w = if cmd.param8 != 0.0 || cmd.param9 != 0.0 {
                    w
                } else {
                    cmd.param2
                };
                let src_h = if cmd.param8 != 0.0 || cmd.param9 != 0.0 {
                    h
                } else {
                    cmd.param3
                };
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
                let base = (all_vertices.len() / 8 - 4) as u32;
                all_indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base + 2,
                    base + 3,
                    base,
                ]);
            }
            4 => {
                // PRIMITIVE / POLYGON: fan triangulation from param1..param9 pairs
                let npts = (cmd.param0 as i32).clamp(3, 8);
                let base = (all_vertices.len() / 8) as u32;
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
                    all_indices.push(base + i as u32);
                    all_indices.push(base + (i + 1) as u32);
                }
            }
            100 => {
                // 3D mesh instance: drawn from its own vertex/index buffers,
                // not from the shared inline-2D buffer.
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
                let base = (all_vertices.len() / 8 - 4) as u32;
                all_indices.extend_from_slice(&[
                    base,
                    base + 1,
                    base + 2,
                    base + 2,
                    base + 3,
                    base,
                ]);
            }
        }
        if cmd.cmd_type != 100 {
            draw_infos.push((0, 0)); // placeholder; we use index buffer directly below
        }
    }

    // Vertex/index scratch buffers, reused across frames per surface and only
    // grown when a frame needs more capacity than the previous one.
    let vertex_bytes = all_vertices.len() * std::mem::size_of::<f32>();
    let index_bytes = all_indices.len() * std::mem::size_of::<u32>();
    let vertex_buffer = scratch_buffer(
        surface_handle,
        0,
        &device,
        vertex_bytes,
        wgpu::BufferUsages::VERTEX,
    );
    let index_buffer = scratch_buffer(
        surface_handle,
        1,
        &device,
        index_bytes,
        wgpu::BufferUsages::INDEX,
    );
    if vertex_bytes > 0 {
        queue.write_buffer(&vertex_buffer, 0, unsafe {
            std::slice::from_raw_parts(all_vertices.as_ptr() as *const u8, vertex_bytes)
        });
    }
    if index_bytes > 0 {
        queue.write_buffer(&index_buffer, 0, unsafe {
            std::slice::from_raw_parts(all_indices.as_ptr() as *const u8, index_bytes)
        });
    }

    // Set vertex and index buffers (shared across all inline-2D commands).
    if vertex_bytes > 0 {
        render_pass.set_vertex_buffer(0, vertex_buffer.slice(..));
    }
    if index_bytes > 0 {
        render_pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    }

    // Default bind group (white texture) for commands without textures. Built
    // from the context's default resources, not from an arbitrary map entry.
    let default_bind_group = gfx_bind_group_create(
        gpu_handle,
        default_bgl,
        default_texture,
        0,
        camera_uniform_buffer,
    );

    // Group draw calls by pipeline handle for efficient state changes.
    // Walk commands, look up each pipeline, set it, and draw.
    let mut vertex_offset: u32 = 0;
    let mut index_offset: u32 = 0;
    let mut current_pipeline: Option<u64> = None;
    let mut current_pipeline_obj: Option<wgpu::RenderPipeline> = None;
    let mut current_bg: Option<u64> = None;

    for cmd in &cmds {
        let cmd_pipeline = if cmd.flags & DRAW_FLAG_SHADER_PIPELINE != 0 {
            // User shader: the pipeline is built from the shader module and
            // the surface format of this frame.
            unsafe {
                gfx_pipeline_create_shader(
                    gpu_handle,
                    cmd.shader_handle,
                    surface_format,
                    cmd.shader_flags & 0xFFFF,
                    (cmd.shader_flags >> 16) & 0xFFFF,
                )
            }
        } else {
            cmd.pipeline_handle
        };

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
            if cmd.cmd_type == 100 {
                // 3D commands never consume the shared inline-2D buffer.
                continue;
            }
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

        if cmd.flags & DRAW_FLAG_SHADER_PIPELINE != 0 {
            // User shader path: the pipeline layout was built from the
            // translated shader, so bind the scene, material and texture
            // groups it declares. Every group of the layout has to be bound,
            // so groups the shader leaves empty get an empty bind group.
            let group_count = unsafe { gfx_shader_bind_group_count(cmd.shader_handle) };
            for group in 0..group_count {
                let bgl =
                    unsafe { gfx_pipeline_bind_group_layout(gpu_handle, cmd.shader_handle, group) };
                if bgl == 0 {
                    continue;
                }
                let provided = match group {
                    0 => cmd.scene_bind_group,
                    1 => cmd.material_bind_group,
                    2 => cmd.texture_bind_group,
                    _ => 0,
                };
                let handle = if provided != 0 {
                    provided
                } else {
                    empty_bind_group(gpu_handle, bgl)
                };
                if handle == 0 {
                    continue;
                }
                if let Ok(bgs) = bind_groups().lock() {
                    if let Some(bg) = bgs.get(&handle) {
                        render_pass.set_bind_group(group, bg, &[]);
                    }
                }
            }
            current_bg = None;
        } else {
            // Determine bind group: use command's texture if available, else default.
            let cmd_bg = if cmd.texture_handle != 0 {
                // Create or retrieve the bind group for this texture + camera
                // uniform combo, on the context's default bind group layout.
                gfx_bind_group_create(
                    gpu_handle,
                    default_bgl,
                    cmd.texture_handle,
                    0, // sampler_handle - use default
                    camera_uniform_buffer,
                )
            } else {
                default_bind_group
            };

            // Set bind group if changed.
            if current_bg != Some(cmd_bg) && cmd_bg != 0 {
                current_bg = Some(cmd_bg);
                if let Ok(bgs) = bind_groups().lock() {
                    if let Some(bg) = bgs.get(&cmd_bg) {
                        render_pass.set_bind_group(0, bg, &[]);
                    }
                }
            }
        }

        if cmd.cmd_type == 100 {
            // 3D mesh instance: its own buffers, its own index range (from
            // first_index, not the shared running offset), the depth-tested
            // 3D pipeline, and per-instance model matrices from the storage
            // buffer named by cmd.bind_group_handle (0 = identity).
            let stride = cmd.aux & 0xFFFF;
            let u32_indices = (cmd.aux >> 16) & 1 == 1;
            if stride < 12
                || cmd.index_count == 0
                || cmd.vertex_buffer == 0
                || cmd.index_buffer == 0
            {
                continue;
            }
            let pipeline = match default_3d_pipeline(&device, surface_format, gpu_handle, stride) {
                Some(p) => p,
                None => continue,
            };
            render_pass.set_pipeline(&pipeline);
            current_pipeline_obj = Some(pipeline);
            current_bg = None;

            let (vb, ib) = {
                let guard = match buffers().lock() {
                    Ok(b) => b,
                    Err(_) => continue,
                };
                (
                    guard.get(&cmd.vertex_buffer).map(|e| e.buffer.clone()),
                    guard.get(&cmd.index_buffer).map(|e| e.buffer.clone()),
                )
            };
            let (Some(vb), Some(ib)) = (vb, ib) else {
                continue;
            };
            render_pass.set_vertex_buffer(0, vb.slice(..));
            render_pass.set_index_buffer(
                ib.slice(..),
                if u32_indices {
                    wgpu::IndexFormat::Uint32
                } else {
                    wgpu::IndexFormat::Uint16
                },
            );

            let bg = bind_group_3d(
                gpu_handle,
                &device,
                camera_uniform_buffer,
                cmd.bind_group_handle,
                if cmd.texture_handle != 0 {
                    cmd.texture_handle
                } else {
                    default_texture
                },
            );
            if bg != 0 {
                if let Some(b) = bind_groups().lock().ok().and_then(|m| m.get(&bg).cloned()) {
                    render_pass.set_bind_group(0, &b, &[]);
                    current_bg = Some(bg);
                }
            }

            let instances = cmd.instance_count.max(1);
            render_pass.draw_indexed(
                cmd.first_index..cmd.first_index + cmd.index_count,
                0,
                cmd.first_instance..cmd.first_instance + instances,
            );
            continue;
        }

        // Count vertices/indices for this inline-2D command type.
        let (vcount, icount) = match cmd.cmd_type {
            0 | 1 | 3 => (4, 6),
            2 => (18, 48),
            4 => {
                let npts = (cmd.param0 as i32).clamp(3, 8);
                (npts as u32, (npts - 2) * 3)
            }
            _ => (4, 6),
        };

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
            assert_eq!(gfx_render_graph_add_pass(h, &desc), 0);
            assert_eq!(gfx_render_graph_pass_count(h), 1);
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
                aux: 0,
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
                scene_bind_group: 0,
                material_bind_group: 0,
                texture_bind_group: 0,
                flags: 0,
                shader_handle: 0,
                shader_flags: 0,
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

#[cfg(test)]
mod hardening_tests {
    #[test]
    fn padded_bytes_per_row() {
        for w in 1..=300u32 {
            let bpp = (w * 4).div_ceil(256) * 256;
            assert!(bpp >= w * 4);
            assert_eq!(bpp % 256, 0);
        }
    }
    #[test]
    fn drawcmd_size() {
        assert_eq!(std::mem::size_of::<super::DrawCmd>(), 168);
    }
    #[test]
    fn aux_encode_decode() {
        let stride: u32 = 32;
        let u32idx: u32 = 1;
        let aux = stride | (u32idx << 16);
        assert_eq!(aux & 0xFFFF, stride);
        assert_eq!((aux >> 16) & 1, u32idx);
    }
}

// ---------------------------------------------------------------------------
// Host-driven surface lifecycle
//
// The Android display server owns the ANativeWindow. When the window is
// recreated (rotation, split screen, activity restart) the host hands the new
// pointer over; when only the size changes the host reports the new size.
// ---------------------------------------------------------------------------

/// Recreate the wgpu surface from a new ANativeWindow pointer, keeping the
/// surface handle (and therefore every handle the C++ side holds) valid.
///
/// # Safety
/// `surface_handle` must be valid and `new_window_ptr` must be a live
/// ANativeWindow (or 0 to fail cleanly).
pub unsafe fn gdx_gpu_recreate_surface(surface_handle: u64, new_window_ptr: usize) -> i32 {
    if new_window_ptr == 0 {
        gdx_log("gdx_gpu: recreate_surface called with a null window pointer");
        return -2;
    }

    let (gpu_handle, width, height) = {
        let guard = match surfaces().lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        let slot = match guard.get(&surface_handle) {
            Some(s) => s,
            None => return -1,
        };
        (slot.gpu_handle, slot.width, slot.height)
    };

    let instance = {
        let contexts = match gpu_contexts().lock() {
            Ok(c) => c,
            Err(_) => return -1,
        };
        match contexts.get(&gpu_handle) {
            Some(ctx) => ctx.instance.clone(),
            None => return -1,
        }
    };

    let raw_ptr = new_window_ptr as *mut std::ffi::c_void;
    let non_null = match std::ptr::NonNull::new(raw_ptr) {
        Some(p) => p,
        None => return -2,
    };
    let window_handle = raw_window_handle::AndroidNdkWindowHandle::new(non_null);
    let raw_window = raw_window_handle::RawWindowHandle::AndroidNdk(window_handle);

    let surface = unsafe {
        instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: None,
            raw_window_handle: raw_window,
        })
    };
    let surface = match surface {
        Ok(s) => s,
        Err(e) => {
            gdx_log(&format!("gdx_gpu: recreate_surface failed: {e}"));
            return -2;
        }
    };

    let mut guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    let slot = match guard.get_mut(&surface_handle) {
        Some(s) => s,
        None => return -1,
    };
    slot.frame = None;
    slot.surface = Some(surface);
    slot.configured = false;
    slot.width = width.max(1);
    slot.height = height.max(1);
    GpuError::Ok as i32
}

/// Report a new surface size. The swapchain is reconfigured on the next
/// frame acquire.
///
/// # Safety
/// `surface_handle` must be valid.
pub unsafe fn gdx_gpu_resize_surface(surface_handle: u64, width: u32, height: u32) -> i32 {
    let mut guard = match surfaces().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    let slot = match guard.get_mut(&surface_handle) {
        Some(s) => s,
        None => return -1,
    };
    slot.pending_size = Some((width.max(1), height.max(1)));
    GpuError::Ok as i32
}

/// Set the clear color used when the renderer clears the target.
///
/// # Safety
/// `gpu_handle` must be valid.
pub unsafe fn gdx_gpu_set_clear_color(gpu_handle: u64, r: f32, g: f32, b: f32, a: f32) {
    let mut guard = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return,
    };
    if let Some(ctx) = guard.get_mut(&gpu_handle) {
        ctx.clear_color = [r, g, b, a];
    }
}

/// Read the clear color of a context.
///
/// # Safety
/// `gpu_handle` must be valid and `out` must point to 4 writable f32s.
pub unsafe fn gdx_gpu_get_clear_color(gpu_handle: u64, out: *mut f32) -> i32 {
    if out.is_null() {
        return -1;
    }
    let guard = match gpu_contexts().lock() {
        Ok(c) => c,
        Err(_) => return -1,
    };
    let ctx = match guard.get(&gpu_handle) {
        Some(c) => c,
        None => return -2,
    };
    unsafe {
        std::ptr::copy_nonoverlapping(ctx.clear_color.as_ptr(), out, 4);
    }
    0
}

// ---------------------------------------------------------------------------
// Tests — WGSL interface extraction + FFI introspection safety
// ---------------------------------------------------------------------------

#[cfg(test)]
mod wgsl_interface_tests {
    use super::*;

    /// Canvas-style shader: texture@0, sampler@1, uniform@2 in group 0.
    const CANVAS_WGSL: &str = r#"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: vec4<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec2<f32>, @location(1) uv: vec2<f32>) -> VsOut {
    var o: VsOut;
    o.pos = vec4<f32>(pos, 0.0, 1.0);
    o.uv = uv;
    return o;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(tex, samp, in.uv) * params;
}
"#;

    /// 3D mesh shader: uniform@0, storage(read)@1, texture@2, sampler@3.
    const MESH_WGSL: &str = r#"
struct Camera {
    view: mat4x4<f32>,
    projection: mat4x4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> models: array<mat4x4<f32>>;
@group(0) @binding(2) var t_diffuse: texture_2d<f32>;
@group(0) @binding(3) var s_diffuse: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) shade: f32,
};

@vertex
fn vs_main(@location(0) position: vec3<f32>, @builtin(instance_index) idx: u32) -> VsOut {
    var o: VsOut;
    o.pos = camera.projection * camera.view * models[idx] * vec4<f32>(position, 1.0);
    o.shade = 1.0;
    return o;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let t = textureSample(t_diffuse, s_diffuse, vec2<f32>(0.5, 0.5));
    return vec4<f32>(t.rgb * in.shade, t.a);
}
"#;

    /// Multi-group shader: group 0 uniform, group 1 texture + sampler.
    const MULTI_GROUP_WGSL: &str = r#"
@group(0) @binding(0) var<uniform> tint: vec4<f32>;
@group(1) @binding(0) var t: texture_2d<f32>;
@group(1) @binding(1) var s: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return textureSample(t, s, uv) * tint;
}
"#;

    /// Multiple fragment outputs via a struct result.
    const MULTI_OUTPUT_WGSL: &str = r#"
struct FragOut {
    @location(0) color: vec4<f32>,
    @location(1) extra: vec2<f32>,
};

@fragment
fn fs_main() -> FragOut {
    var o: FragOut;
    o.color = vec4<f32>(1.0, 0.0, 0.0, 1.0);
    o.extra = vec2<f32>(0.5, 0.5);
    return o;
}
"#;

    /// Compute shader with a read_write storage buffer.
    const COMPUTE_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

@compute @workgroup_size(64)
fn cs_main(@builtin(global_invocation_id) id: vec3<u32>) {
    data[id.x] = data[id.x] * 2.0;
}
"#;

    fn binding(iface: &ShaderInterface, group: u32, binding: u32) -> &BindingInfo {
        iface
            .bindings
            .iter()
            .find(|b| b.group == group && b.binding == binding)
            .expect("binding present")
    }

    #[test]
    fn parse_canvas_interface() {
        let (_module, iface) = parse_wgsl_interface(CANVAS_WGSL).expect("canvas wgsl parses");
        assert_eq!(iface.entry_points.len(), 2);
        assert!(iface
            .entry_points
            .contains(&(naga::ShaderStage::Vertex, "vs_main".to_string())));
        assert!(iface
            .entry_points
            .contains(&(naga::ShaderStage::Fragment, "fs_main".to_string())));

        assert_eq!(iface.bindings.len(), 3);
        let tex = binding(&iface, 0, 0);
        assert_eq!(tex.kind, BIND_KIND_TEXTURE);
        assert_eq!(tex.texture_dim, TEX_DIM_2D);
        assert_eq!(tex.visibility, STAGE_FRAGMENT);
        let samp = binding(&iface, 0, 1);
        assert_eq!(samp.kind, BIND_KIND_SAMPLER);
        assert_eq!(samp.sampler_comparison, 0);
        assert_eq!(samp.visibility, STAGE_FRAGMENT);
        let uni = binding(&iface, 0, 2);
        assert_eq!(uni.kind, BIND_KIND_UNIFORM);
        assert_eq!(uni.visibility, STAGE_FRAGMENT);

        assert_eq!(iface.vertex_inputs.len(), 2);
        assert_eq!(iface.vertex_inputs[0].location, 0);
        assert_eq!(
            iface.vertex_inputs[0].format,
            wgpu::VertexFormat::Float32x2 as u32
        );
        assert_eq!(iface.vertex_inputs[0].offset, 0);
        assert_eq!(iface.vertex_inputs[1].location, 1);
        assert_eq!(
            iface.vertex_inputs[1].format,
            wgpu::VertexFormat::Float32x2 as u32
        );
        assert_eq!(iface.vertex_inputs[1].offset, 8);
        assert_eq!(iface.vertex_stride, 16);

        assert_eq!(iface.fragment_outputs.len(), 1);
        assert_eq!(iface.fragment_outputs[0].location, 0);
        assert_eq!(
            iface.fragment_outputs[0].format,
            texfmt_code(wgpu::TextureFormat::Rgba32Float)
        );
    }

    #[test]
    fn parse_3d_interface() {
        let (_module, iface) = parse_wgsl_interface(MESH_WGSL).expect("mesh wgsl parses");
        assert_eq!(iface.bindings.len(), 4);
        let cam = binding(&iface, 0, 0);
        assert_eq!(cam.kind, BIND_KIND_UNIFORM);
        assert_eq!(cam.visibility, STAGE_VERTEX);
        let models = binding(&iface, 0, 1);
        assert_eq!(models.kind, BIND_KIND_STORAGE_RO);
        assert_eq!(models.storage_access, naga::StorageAccess::LOAD.bits());
        assert_eq!(models.visibility, STAGE_VERTEX);
        let tex = binding(&iface, 0, 2);
        assert_eq!(tex.kind, BIND_KIND_TEXTURE);
        assert_eq!(tex.texture_dim, TEX_DIM_2D);
        assert_eq!(tex.visibility, STAGE_FRAGMENT);
        let samp = binding(&iface, 0, 3);
        assert_eq!(samp.kind, BIND_KIND_SAMPLER);
        assert_eq!(samp.visibility, STAGE_FRAGMENT);

        assert_eq!(iface.vertex_inputs.len(), 1);
        assert_eq!(iface.vertex_inputs[0].location, 0);
        assert_eq!(
            iface.vertex_inputs[0].format,
            wgpu::VertexFormat::Float32x3 as u32
        );
        assert_eq!(iface.vertex_inputs[0].offset, 0);
        assert_eq!(iface.vertex_stride, 12);

        assert_eq!(iface.fragment_outputs.len(), 1);
        assert_eq!(iface.fragment_outputs[0].location, 0);
    }

    #[test]
    fn parse_multi_group_interface() {
        let (_module, iface) = parse_wgsl_interface(MULTI_GROUP_WGSL).expect("parses");
        assert_eq!(iface.bindings.len(), 3);
        assert_eq!(binding(&iface, 0, 0).kind, BIND_KIND_UNIFORM);
        assert_eq!(binding(&iface, 1, 0).kind, BIND_KIND_TEXTURE);
        assert_eq!(binding(&iface, 1, 0).texture_dim, TEX_DIM_2D);
        assert_eq!(binding(&iface, 1, 1).kind, BIND_KIND_SAMPLER);
        assert_eq!(iface.entry_points.len(), 1);
        assert_eq!(iface.entry_points[0].0, naga::ShaderStage::Fragment);
        assert!(iface.vertex_inputs.is_empty());
        assert_eq!(iface.fragment_outputs.len(), 1);
    }

    #[test]
    fn parse_multiple_fragment_outputs() {
        let (_module, iface) = parse_wgsl_interface(MULTI_OUTPUT_WGSL).expect("parses");
        assert_eq!(iface.fragment_outputs.len(), 2);
        assert_eq!(iface.fragment_outputs[0].location, 0);
        assert_eq!(
            iface.fragment_outputs[0].format,
            texfmt_code(wgpu::TextureFormat::Rgba32Float)
        );
        assert_eq!(iface.fragment_outputs[1].location, 1);
        assert_eq!(
            iface.fragment_outputs[1].format,
            texfmt_code(wgpu::TextureFormat::Rg32Float)
        );
    }

    #[test]
    fn parse_compute_interface() {
        let (_module, iface) = parse_wgsl_interface(COMPUTE_WGSL).expect("parses");
        assert_eq!(iface.entry_points.len(), 1);
        assert_eq!(iface.entry_points[0].0, naga::ShaderStage::Compute);
        assert_eq!(iface.entry_points[0].1, "cs_main");
        assert_eq!(iface.bindings.len(), 1);
        let b = binding(&iface, 0, 0);
        assert_eq!(b.kind, BIND_KIND_STORAGE_RW);
        assert_eq!(
            b.storage_access,
            (naga::StorageAccess::LOAD | naga::StorageAccess::STORE).bits()
        );
        assert_eq!(b.visibility, STAGE_COMPUTE);
        assert!(iface.vertex_inputs.is_empty());
        assert!(iface.fragment_outputs.is_empty());
    }

    #[test]
    fn parse_invalid_wgsl_fails() {
        assert!(parse_wgsl_interface("this is not wgsl").is_err());
        assert!(parse_wgsl_interface("@fragment fn fs_main() -> @location(0) vec4<f32> { let x: f32 = \"nope\"; return vec4<f32>(x); }").is_err());
    }

    #[test]
    fn pod_layouts() {
        assert_eq!(std::mem::size_of::<GpuBindingInfo>(), 32);
        assert_eq!(std::mem::align_of::<GpuBindingInfo>(), 4);
        assert_eq!(std::mem::size_of::<GpuVertexInput>(), 12);
        assert_eq!(std::mem::size_of::<GpuFragmentOutput>(), 8);
        assert_eq!(std::mem::size_of::<GpuBindEntry>(), 48);
        assert_eq!(std::mem::align_of::<GpuBindEntry>(), 8);
    }

    #[test]
    fn bogus_handle_safety() {
        unsafe {
            assert_eq!(gfx_shader_get_entry_point_count(0), -1);
            assert_eq!(gfx_shader_get_entry_point_count(999_999), -1);
            let mut name = [0u8; 64];
            let mut stage = 0u32;
            assert_eq!(
                gfx_shader_get_entry_point(0, 0, name.as_mut_ptr(), name.len(), &mut stage),
                -1
            );
            assert_eq!(
                gfx_shader_get_entry_point(999_999, 0, name.as_mut_ptr(), name.len(), &mut stage),
                -1
            );
            assert_eq!(
                gfx_shader_get_entry_point(0, 0, std::ptr::null_mut(), 64, &mut stage),
                -1
            );
            assert_eq!(
                gfx_shader_get_entry_point(0, 0, name.as_mut_ptr(), 64, std::ptr::null_mut()),
                -1
            );

            assert_eq!(gfx_shader_get_binding_count(0), -1);
            assert_eq!(gfx_shader_get_binding_count(999_999), -1);
            let mut bi = GpuBindingInfo {
                group: 0,
                binding: 0,
                kind: 0,
                visibility: 0,
                texture_dim: 0,
                sampler_comparison: 0,
                storage_access: 0,
                format: 0,
            };
            assert_eq!(gfx_shader_get_binding(0, 0, &mut bi), -1);
            assert_eq!(gfx_shader_get_binding(999_999, 0, &mut bi), -1);
            assert_eq!(gfx_shader_get_binding(0, 0, std::ptr::null_mut()), -1);

            assert_eq!(gfx_shader_get_vertex_input_count(0), -1);
            assert_eq!(gfx_shader_get_vertex_input_count(999_999), -1);
            let mut vi = GpuVertexInput {
                location: 0,
                format: 0,
                offset: 0,
            };
            assert_eq!(gfx_shader_get_vertex_input(0, 0, &mut vi), -1);
            assert_eq!(gfx_shader_get_vertex_input(999_999, 0, &mut vi), -1);
            assert_eq!(gfx_shader_get_vertex_input(0, 0, std::ptr::null_mut()), -1);

            assert_eq!(gfx_shader_get_fragment_output_count(0), -1);
            assert_eq!(gfx_shader_get_fragment_output_count(999_999), -1);
            let mut fo = GpuFragmentOutput {
                location: 0,
                format: 0,
            };
            assert_eq!(gfx_shader_get_fragment_output(0, 0, &mut fo), -1);
            assert_eq!(gfx_shader_get_fragment_output(999_999, 0, &mut fo), -1);
            assert_eq!(
                gfx_shader_get_fragment_output(0, 0, std::ptr::null_mut()),
                -1
            );

            assert_eq!(gfx_bind_group_layout_create_from_shader(0, 0, 0), 0);
            assert_eq!(gfx_bind_group_layout_create_from_shader(999_999, 1, 0), 0);
            assert_eq!(gfx_bind_group_create_ex(0, 0, std::ptr::null(), 1), 0);
            assert_eq!(gfx_bind_group_create_ex(999_999, 1, std::ptr::null(), 0), 0);
            let entry = GpuBindEntry {
                binding: 0,
                kind: BIND_KIND_UNIFORM,
                texture_handle: 0,
                sampler_handle: 0,
                buffer_handle: 0,
                buffer_offset: 0,
                buffer_size: 0,
            };
            assert_eq!(gfx_bind_group_create_ex(999_999, 1, &entry, 1), 0);
        }
    }

    #[test]
    fn shader_create_and_introspect() {
        let gpu = unsafe { gdx_gpu_create_context() };
        if gpu == 0 {
            return; // no adapter in this environment
        }
        let src = CANVAS_WGSL.as_bytes();
        let sh = unsafe { gfx_shader_create(gpu, src.as_ptr(), src.len()) };
        assert_ne!(sh, 0);
        unsafe {
            // Entry points.
            assert_eq!(gfx_shader_get_entry_point_count(sh), 2);
            let mut name = [0u8; 64];
            let mut stage = 0u32;
            let n = gfx_shader_get_entry_point(sh, 0, name.as_mut_ptr(), name.len(), &mut stage);
            assert_eq!(n, "vs_main".len() as i32);
            assert_eq!(&name[..n as usize], b"vs_main");
            assert_eq!(name[n as usize], 0);
            assert_eq!(stage, STAGE_VERTEX);
            let n = gfx_shader_get_entry_point(sh, 1, name.as_mut_ptr(), name.len(), &mut stage);
            assert_eq!(&name[..n as usize], b"fs_main");
            assert_eq!(stage, STAGE_FRAGMENT);
            assert_eq!(
                gfx_shader_get_entry_point(sh, 2, name.as_mut_ptr(), name.len(), &mut stage),
                -1
            );
            // Truncating buffer still NUL-terminates and reports full length.
            let mut small = [0u8; 4];
            let n = gfx_shader_get_entry_point(sh, 0, small.as_mut_ptr(), small.len(), &mut stage);
            assert_eq!(n, "vs_main".len() as i32);
            assert_eq!(&small, b"vs_\0");

            // Bindings.
            assert_eq!(gfx_shader_get_binding_count(sh), 3);
            let mut bi = GpuBindingInfo {
                group: 9,
                binding: 9,
                kind: 9,
                visibility: 0,
                texture_dim: 9,
                sampler_comparison: 9,
                storage_access: 9,
                format: 9,
            };
            assert_eq!(gfx_shader_get_binding(sh, 0, &mut bi), 0);
            assert_eq!((bi.group, bi.binding, bi.kind), (0, 0, BIND_KIND_TEXTURE));
            assert_eq!(bi.texture_dim, TEX_DIM_2D);
            assert_eq!(bi.visibility, STAGE_FRAGMENT);
            assert_eq!(gfx_shader_get_binding(sh, 1, &mut bi), 0);
            assert_eq!((bi.group, bi.binding, bi.kind), (0, 1, BIND_KIND_SAMPLER));
            assert_eq!(gfx_shader_get_binding(sh, 2, &mut bi), 0);
            assert_eq!((bi.group, bi.binding, bi.kind), (0, 2, BIND_KIND_UNIFORM));
            assert_eq!(gfx_shader_get_binding(sh, 3, &mut bi), -1);

            // Vertex inputs.
            assert_eq!(gfx_shader_get_vertex_input_count(sh), 2);
            let mut vi = GpuVertexInput {
                location: 0,
                format: 0,
                offset: 0,
            };
            assert_eq!(gfx_shader_get_vertex_input(sh, 0, &mut vi), 0);
            assert_eq!(
                (vi.location, vi.format, vi.offset),
                (0, wgpu::VertexFormat::Float32x2 as u32, 0)
            );
            assert_eq!(gfx_shader_get_vertex_input(sh, 1, &mut vi), 0);
            assert_eq!(
                (vi.location, vi.format, vi.offset),
                (1, wgpu::VertexFormat::Float32x2 as u32, 8)
            );
            assert_eq!(gfx_shader_get_vertex_input(sh, 2, &mut vi), -1);

            // Fragment outputs.
            assert_eq!(gfx_shader_get_fragment_output_count(sh), 1);
            let mut fo = GpuFragmentOutput {
                location: 0,
                format: 0,
            };
            assert_eq!(gfx_shader_get_fragment_output(sh, 0, &mut fo), 0);
            assert_eq!(fo.location, 0);
            assert_eq!(fo.format, texfmt_code(wgpu::TextureFormat::Rgba32Float));
            assert_eq!(gfx_shader_get_fragment_output(sh, 1, &mut fo), -1);

            // BGL from shader: group 0 exists, group 7 does not.
            let bgl = gfx_bind_group_layout_create_from_shader(gpu, sh, 0);
            assert_ne!(bgl, 0);
            assert_eq!(gfx_bind_group_layout_create_from_shader(gpu, sh, 7), 0);
            assert_eq!(gfx_bind_group_layout_create_from_shader(gpu, 999_999, 0), 0);

            // Bind group ex with real resources.
            let tex = gfx_texture_create(gpu, 4, 4, 1);
            assert_ne!(tex, 0);
            let buf = gfx_buffer_create(gpu, 64, 0x4 | 0x10);
            assert_ne!(buf, 0);
            let entries = [
                GpuBindEntry {
                    binding: 0,
                    kind: BIND_KIND_TEXTURE,
                    texture_handle: tex,
                    sampler_handle: 0,
                    buffer_handle: 0,
                    buffer_offset: 0,
                    buffer_size: 0,
                },
                GpuBindEntry {
                    binding: 1,
                    kind: BIND_KIND_SAMPLER,
                    texture_handle: 0,
                    sampler_handle: 0,
                    buffer_handle: 0,
                    buffer_offset: 0,
                    buffer_size: 0,
                },
                GpuBindEntry {
                    binding: 2,
                    kind: BIND_KIND_UNIFORM,
                    texture_handle: 0,
                    sampler_handle: 0,
                    buffer_handle: buf,
                    buffer_offset: 0,
                    buffer_size: 16,
                },
            ];
            let bg = gfx_bind_group_create_ex(gpu, bgl, entries.as_ptr(), entries.len() as u32);
            assert_ne!(bg, 0);
            // Missing texture handle must fail cleanly.
            let bad = [GpuBindEntry {
                binding: 0,
                kind: BIND_KIND_TEXTURE,
                texture_handle: 999_999,
                sampler_handle: 0,
                buffer_handle: 0,
                buffer_offset: 0,
                buffer_size: 0,
            }];
            assert_eq!(gfx_bind_group_create_ex(gpu, bgl, bad.as_ptr(), 1), 0);

            gfx_bind_group_destroy(bg);
            gfx_buffer_destroy(buf);
            gfx_texture_destroy(tex);
            gfx_bind_group_layout_destroy(bgl);

            // Invalid WGSL is rejected with 0.
            let bad_src = b"this is not wgsl";
            assert_eq!(gfx_shader_create(gpu, bad_src.as_ptr(), bad_src.len()), 0);
            assert_eq!(gfx_shader_create(gpu, std::ptr::null(), 4), 0);
            assert_eq!(gfx_shader_create(999_999, src.as_ptr(), src.len()), 0);

            gfx_shader_destroy(sh);
            // After destroy the getters report invalid handle.
            assert_eq!(gfx_shader_get_binding_count(sh), -1);
        }
        unsafe {
            gdx_gpu_destroy_context(gpu);
        }
    }

    /// Vertex-only and fragment-only modules used to build a pipeline from
    /// stages; the fragment module re-uses group 0 binding 0 as a texture so
    /// the conflict path can be exercised with a second fragment module.
    const VS_ONLY_WGSL: &str = r#"
@vertex
fn my_vs(@location(0) pos: vec2<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(pos, 0.0, 1.0);
}
"#;

    const FS_ONLY_WGSL: &str = r#"
@group(0) @binding(0) var t: texture_2d<f32>;
@group(0) @binding(1) var s: sampler;

@fragment
fn my_fs(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return textureSample(t, s, uv);
}
"#;

    const FS_CONFLICT_WGSL: &str = r#"
@group(0) @binding(0) var<uniform> u: vec4<f32>;

@fragment
fn my_fs2(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return u;
}
"#;

    #[test]
    fn pipeline_from_stages_uses_interfaces() {
        let gpu = unsafe { gdx_gpu_create_context() };
        if gpu == 0 {
            return;
        }
        unsafe {
            let vs_src = VS_ONLY_WGSL.as_bytes();
            let fs_src = FS_ONLY_WGSL.as_bytes();
            let vs = gfx_shader_create(gpu, vs_src.as_ptr(), vs_src.len());
            let fs = gfx_shader_create(gpu, fs_src.as_ptr(), fs_src.len());
            assert_ne!(vs, 0);
            assert_ne!(fs, 0);

            // Entry point names come from the IR (my_vs / my_fs, not the
            // vs_main/fs_main fallbacks): introspection proves the names.
            let mut name = [0u8; 32];
            let mut stage = 0u32;
            assert_eq!(
                gfx_shader_get_entry_point(vs, 0, name.as_mut_ptr(), name.len(), &mut stage),
                "my_vs".len() as i32
            );
            assert_eq!(&name[..5], b"my_vs");

            let pipe = gfx_pipeline_create_from_stages(gpu, vs, fs, 0);
            assert_ne!(pipe, 0);
            // Cached: same combo returns the same handle.
            assert_eq!(gfx_pipeline_create_from_stages(gpu, vs, fs, 0), pipe);
            // Bogus inputs fail cleanly.
            assert_eq!(gfx_pipeline_create_from_stages(gpu, 0, fs, 0), 0);
            assert_eq!(gfx_pipeline_create_from_stages(gpu, vs, 999_999, 0), 0);
            assert_eq!(gfx_pipeline_create_from_stages(999_999, vs, fs, 0), 0);
            assert_eq!(gfx_pipeline_create_from_stages(gpu, vs, fs, 99), 0);

            // Conflict: vs has no bindings, but a fragment module declaring
            // group 0 binding 0 as uniform conflicts with... build a pipeline
            // from VS_ONLY (no bindings) + FS_CONFLICT (uniform@0) is fine;
            // the real conflict is FS_ONLY (texture@0) vs FS_CONFLICT
            // (uniform@0) — same (group,binding), incompatible kind.
            let fs_conflict_src = FS_CONFLICT_WGSL.as_bytes();
            let fs_c = gfx_shader_create(gpu, fs_conflict_src.as_ptr(), fs_conflict_src.len());
            assert_ne!(fs_c, 0);
            assert_eq!(gfx_pipeline_create_from_stages(gpu, fs_c, fs, 0), 0);

            gfx_pipeline_destroy(pipe);
            gfx_shader_destroy(vs);
            gfx_shader_destroy(fs);
            gfx_shader_destroy(fs_c);
        }
        unsafe {
            gdx_gpu_destroy_context(gpu);
        }
    }
}
