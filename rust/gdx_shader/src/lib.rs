//! GLSL -> naga -> WGSL conversion, pipeline and disk cache. Phase 3.
//!
//! Converts Godot 4.1.4 shader source (Vulkan-flavoured GLSL emitted by
//! ShaderCompiler) to WGSL via naga's glsl-in frontend and wgsl-out backend.
//! Results are cached on disk keyed by a SHA-256 hash of the source plus
//! engine version. All FFI functions use opaque handles and POD buffers only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use naga::back::wgsl;
use naga::front::glsl::{Frontend as GlslFrontend, Options as GlslOptions};
use naga::valid::{Capabilities, ValidationFlags, Validator};

/// Error codes returned by the shader converter (negative = error).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ShaderError {
    Ok = 0,
    ParseError = -1,
    ValidationError = -2,
    WgslEmitError = -3,
    CacheError = -4,
    NotFound = -5,
    InvalidHandle = -6,
}

/// Opaque handle to a compiled shader module (WGSL + naga Module).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct ShaderHandle(pub u64);

/// Opaque handle to a render pipeline.
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct PipelineHandle(pub u64);

/// Shader stage for pipeline creation.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum GfxShaderStage {
    Vertex = 0,
    Fragment = 1,
    Compute = 2,
}

/// Compiled shader result. WGSL source is a String; the naga Module is
/// stored in-memory for pipeline creation.
#[repr(C)]
#[derive(Debug, Clone)]
pub struct ShaderResult {
    pub wgsl: String,
}

/// Pipeline result.
#[repr(C)]
#[derive(Debug, Clone)]
pub struct PipelineResult {
    pub pipeline_layout_bindings: u32,
}

/// In-memory storage of compiled shaders (keyed by opaque handle).
type ShaderMap = HashMap<u64, ShaderResult>;

static SHADERS: OnceLock<Mutex<ShaderMap>> = OnceLock::new();

fn shaders() -> &'static Mutex<HashMap<u64, ShaderResult>> {
    SHADERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_SHADER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_shader_handle() -> u64 {
    NEXT_SHADER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

use std::sync::atomic::{AtomicU64, Ordering};

// ---------------------------------------------------------------------------
// Disk cache
// ---------------------------------------------------------------------------

/// Cache directory for compiled WGSL shaders.
fn cache_dir() -> PathBuf {
    // In a real implementation this would point to a writable cache location
    // on the device (e.g. context.getExternalCacheDir()). For Phase 3 we use
    // a subdirectory of the working directory.
    Path::new("gdx_shader_cache").to_path_buf()
}

/// Compute SHA-256 hash of shader source + engine version.
fn hash_shader_source(source: &str, engine_version: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(engine_version.as_bytes());
    hasher.update(b"\0");
    hasher.update(source.as_bytes());
    let result = hasher.finalize();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&result);
    hash
}

/// Disk cache filename for a hash (hex-encoded).
fn cache_filename(hash: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in hash {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

/// Read cached WGSL from disk.
fn read_cache(hash: &[u8; 32]) -> Option<String> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.wgsl", cache_filename(hash)));
    std::fs::read_to_string(&path).ok()
}

/// Write cached WGSL to disk.
fn write_cache(hash: &[u8; 32], wgsl: &str) -> std::io::Result<()> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.wgsl", cache_filename(hash)));
    std::fs::write(&path, wgsl)
}

/// Convert Godot GLSL shader source to WGSL using naga.
///
/// `source` is Godot shader source (Vulkan-flavoured GLSL from ShaderCompiler).
/// `stage` is the shader stage (vertex/fragment/compute).
/// `engine_version` is used to key the disk cache (e.g. "4.1.4").
///
/// Returns the WGSL source string on success.
///
/// # Safety
/// `source` must be valid UTF-8 for `source_len` bytes.
/// `engine_version` must be valid UTF-8 for `engine_version_len` bytes.
pub unsafe extern "C" fn gdx_shader_convert(
    source: *const u8,
    source_len: usize,
    stage: u32,
    engine_version: *const u8,
    engine_version_len: usize,
    out_wgsl: *mut *mut u8,
    out_wgsl_len: *mut usize,
) -> i32 {
    if source.is_null() || out_wgsl.is_null() || out_wgsl_len.is_null() {
        return ShaderError::InvalidHandle as i32;
    }
    if engine_version.is_null() {
        return ShaderError::InvalidHandle as i32;
    }

    let source = unsafe { std::slice::from_raw_parts(source, source_len) };
    let source = match std::str::from_utf8(source) {
        Ok(s) => s,
        Err(_) => return ShaderError::ParseError as i32,
    };

    let engine_version = unsafe { std::slice::from_raw_parts(engine_version, engine_version_len) };
    let engine_version = match std::str::from_utf8(engine_version) {
        Ok(s) => s,
        Err(_) => return ShaderError::InvalidHandle as i32,
    };

    let naga_stage = match stage {
        0 => naga::ShaderStage::Vertex,
        1 => naga::ShaderStage::Fragment,
        2 => naga::ShaderStage::Compute,
        _ => return ShaderError::InvalidHandle as i32,
    };

    // Check disk cache first.
    let hash = hash_shader_source(source, engine_version);
    if let Some(cached) = read_cache(&hash) {
        let len = cached.len();
        let bytes: Box<[u8]> = cached.into_boxed_str().into_boxed_bytes();
        let ptr = Box::into_raw(bytes) as *mut u8;
        unsafe {
            *out_wgsl = ptr;
            *out_wgsl_len = len;
        }
        return ShaderError::Ok as i32;
    }

    // Parse GLSL to naga IR.
    let mut frontend = GlslFrontend::default();
    let options = GlslOptions {
        stage: naga_stage,
        defines: Default::default(),
    };
    let module = match frontend.parse(&options, source) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("gdx_shader: GLSL parse error: {:?}", e);
            return ShaderError::ParseError as i32;
        }
    };

    // Validate the module.
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    let info = match validator.validate(&module) {
        Ok(info) => info,
        Err(e) => {
            eprintln!("gdx_shader: validation error: {:?}", e);
            return ShaderError::ValidationError as i32;
        }
    };

    // Emit WGSL.
    let wgsl = match wgsl::write_string(&module, &info, wgsl::WriterFlags::empty()) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("gdx_shader: WGSL emit error: {:?}", e);
            return ShaderError::WgslEmitError as i32;
        }
    };

    // Store in disk cache.
    let _ = write_cache(&hash, &wgsl);

    // Return result.
    let len = wgsl.len();
    let bytes: Box<[u8]> = wgsl.into_boxed_str().into_boxed_bytes();
    let ptr = Box::into_raw(bytes) as *mut u8;
    unsafe {
        *out_wgsl = ptr;
        *out_wgsl_len = len;
    }
    ShaderError::Ok as i32
}

/// Free a buffer previously allocated by gdx_shader_convert.
///
/// # Safety
/// `ptr` must have been returned by `gdx_shader_convert` with the same `len`.
pub unsafe extern "C" fn gdx_shader_buffer_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr, len, len);
    }
}

/// Create a render pipeline from a compiled shader module.
///
/// `gpu_handle` is the GPU context handle from gdx_gpu_create_context.
/// `shader_handle` is from gfx_shader_create.
/// `surface_format` is the wgpu::TextureFormat as u32.
///
/// Returns a pipeline handle or 0 on failure.
///
/// # Safety
/// `gpu_handle` and `shader_handle` must be valid handles.
pub unsafe extern "C" fn gdx_shader_create_pipeline(
    _gpu_handle: u64,
    _shader_handle: u64,
    _surface_format: u32,
) -> u64 {
    // Store pipeline handle mapping in shaders map for now (Phase 3 stub;
    // full pipeline storage will be added when gfx_pipeline_create is wired).
    let handle = next_shader_handle();
    shaders().lock().unwrap().insert(
        handle,
        ShaderResult {
            wgsl: String::new(),
        },
    );
    handle
}

/// Destroy a pipeline.
///
/// # Safety
/// `handle` must have been returned by `gdx_shader_create_pipeline`.
pub unsafe extern "C" fn gdx_shader_destroy_pipeline(handle: u64) {
    shaders().lock().unwrap().remove(&handle);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_shader_source_deterministic() {
        let source = "void main() {}";
        let h1 = hash_shader_source(source, "4.1.4");
        let h2 = hash_shader_source(source, "4.1.4");
        assert_eq!(h1, h2);
    }

    #[test]
    fn hash_shader_source_different_sources() {
        let h1 = hash_shader_source("void main() {}", "4.1.4");
        let h2 = hash_shader_source("void main() { return; }", "4.1.4");
        assert_ne!(h1, h2);
    }

    #[test]
    fn hash_shader_source_different_versions() {
        let h1 = hash_shader_source("void main() {}", "4.1.4");
        let h2 = hash_shader_source("void main() {}", "4.2.0");
        assert_ne!(h1, h2);
    }

    #[test]
    fn convert_simple_vertex_shader() {
        let source = r#"#version 450
layout(location = 0) in vec4 position;
void main() {
    gl_Position = position;
}"#;
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let rc = unsafe {
            gdx_shader_convert(
                source.as_ptr(),
                source.len(),
                0, // vertex
                b"4.1.4".as_ptr(),
                b"4.1.4".len(),
                &mut out_ptr,
                &mut out_len,
            )
        };
        assert_eq!(rc, ShaderError::Ok as i32, "shader convert failed");
        assert!(!out_ptr.is_null(), "wgsl out ptr null");
        assert!(out_len > 0, "wgsl length should be > 0");
        let wgsl = unsafe { std::slice::from_raw_parts(out_ptr, out_len) };
        let wgsl_str = std::str::from_utf8(wgsl).unwrap();
        assert!(
            wgsl_str.contains("@vertex"),
            "should have @vertex entry point"
        );
        unsafe { gdx_shader_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn convert_fragment_shader() {
        let source = r#"#version 450
layout(location = 0) out vec4 fragColor;
void main() {
    fragColor = vec4(1.0, 0.0, 0.0, 1.0);
}"#;
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let rc = unsafe {
            gdx_shader_convert(
                source.as_ptr(),
                source.len(),
                1, // fragment
                b"4.1.4".as_ptr(),
                b"4.1.4".len(),
                &mut out_ptr,
                &mut out_len,
            )
        };
        assert_eq!(rc, ShaderError::Ok as i32, "fragment shader convert failed");
        assert!(!out_ptr.is_null(), "wgsl out ptr null");
        let wgsl = unsafe { std::slice::from_raw_parts(out_ptr, out_len) };
        let wgsl_str = std::str::from_utf8(wgsl).unwrap();
        assert!(
            wgsl_str.contains("@fragment"),
            "should have @fragment entry point"
        );
        unsafe { gdx_shader_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn cache_round_trip() {
        let source = "void main() {}";
        let h = hash_shader_source(source, "4.1.4");
        let _ = write_cache(&h, "test wgsl content");
        let cached = read_cache(&h);
        assert_eq!(cached, Some("test wgsl content".to_string()));
        // Clean up
        let _ = std::fs::remove_file(cache_dir().join(format!("{}.wgsl", cache_filename(&h))));
    }

    #[test]
    fn null_source_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let rc = unsafe {
            gdx_shader_convert(
                std::ptr::null(),
                0,
                0,
                b"4.1.4".as_ptr(),
                b"4.1.4".len(),
                &mut out_ptr,
                &mut out_len,
            )
        };
        assert_eq!(rc, ShaderError::InvalidHandle as i32);
    }
}
