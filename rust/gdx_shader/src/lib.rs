//! Godot Shader Language -> WGSL translation, pipeline and disk cache.
//!
//! The engine's `.gdshader` sources are translated straight into WGSL: the
//! Godot shader language is parsed here, built-ins and uniform hints are
//! mapped onto wgpu bind groups, and the result is validated with naga using
//! the capabilities of the adapter that will run it. No Vulkan GLSL or SPIR-V
//! intermediate is involved.

use std::path::{Path, PathBuf};

use naga::back::wgsl;
use naga::front::glsl::{Frontend as GlslFrontend, Options as GlslOptions};
use naga::front::wgsl as wgsl_front;
use naga::valid::{Capabilities, ValidationFlags, Validator};
use sha2::{Digest, Sha256};

pub mod caps;
pub mod lang;

use caps::{caps_from_flags, ShaderCaps};
use lang::ast::ShaderMode;
use lang::emit::{translate, Translation};
use lang::lexer::ShaderError as LangError;
use lang::parser::parse;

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
    UnsupportedDialect = -7,
}

/// Header of the translation blob returned by [`gdx_shader_translate`].
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct GdxShaderTranslationHeader {
    pub total_size: u32,
    pub wgsl_offset: u32,
    pub wgsl_len: u32,
    pub names_offset: u32,
    pub names_len: u32,
    pub uniforms_offset: u32,
    pub uniforms_count: u32,
    pub textures_offset: u32,
    pub textures_count: u32,
    pub mode: u32,
    pub render_flags: u32,
    pub uniform_buffer_size: u32,
    pub flags: u32,
}

/// Description of one value uniform inside the material uniform buffer.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct GdxShaderUniformInfo {
    pub name_offset: u32,
    pub name_len: u32,
    pub type_code: u32,
    pub offset: u32,
    pub size: u32,
    pub array_size: u32,
    pub flags: u32,
}

/// Description of one texture binding.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct GdxShaderTextureInfo {
    pub name_offset: u32,
    pub name_len: u32,
    pub type_code: u32,
    pub group: u32,
    pub binding: u32,
    pub sampler_binding: u32,
    pub flags: u32,
}

pub const TRANSLATION_FLAG_HAS_VERTEX: u32 = 1 << 0;
pub const TRANSLATION_FLAG_HAS_FRAGMENT: u32 = 1 << 1;

/// Cache directory for translated shaders.
fn cache_dir() -> PathBuf {
    static OVERRIDE: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);
    if let Ok(guard) = OVERRIDE.read() {
        if let Some(dir) = guard.as_ref() {
            return dir.clone();
        }
    }
    Path::new("gdx_shader_cache").to_path_buf()
}

/// Override the directory used for the translated-shader disk cache.
pub fn set_cache_dir(dir: String) {
    static OVERRIDE: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);
    if let Ok(mut guard) = OVERRIDE.write() {
        *guard = Some(PathBuf::from(dir));
    }
}

/// Compute SHA-256 hash of shader source + engine version + capabilities.
fn hash_shader_source(source: &str, engine_version: &str, caps_key: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(engine_version.as_bytes());
    hasher.update(b"\0");
    hasher.update(caps_key.as_bytes());
    hasher.update(b"\0");
    hasher.update(source.as_bytes());
    let result = hasher.finalize();
    let mut hash = [0u8; 32];
    hash.copy_from_slice(&result);
    hash
}

fn cache_filename(hash: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in hash {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn read_cache(hash: &[u8; 32]) -> Option<Vec<u8>> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.bin", cache_filename(hash)));
    std::fs::read(path).ok()
}

fn write_cache(hash: &[u8; 32], data: &[u8]) -> std::io::Result<()> {
    let dir = cache_dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.bin", cache_filename(hash)));
    std::fs::write(path, data)
}

/// Translate Godot Shader Language source into WGSL.
///
/// `caps` describes the adapter that will run the shader; the emitted WGSL
/// only uses features that adapter supports and the result is validated with
/// naga under the same capability set.
pub fn translate_source(source: &str, caps: &ShaderCaps) -> Result<Translation, LangError> {
    let ast = parse(source)?;
    let translation = translate(&ast, caps)?;

    let module = wgsl_front::parse_str(&translation.wgsl)
        .map_err(|e| LangError::new(1, 1, format!("generated WGSL failed to parse: {e}")))?;
    Validator::new(ValidationFlags::all(), caps.naga_capabilities())
        .validate(&module)
        .map_err(|e| {
            let inner = e.into_inner();
            let detail = match &inner {
                naga::valid::ValidationError::EntryPoint {
                    stage,
                    name,
                    source,
                } => {
                    format!("entry point {name} ({stage:?}): {source}")
                }
                other => format!("{other}"),
            };
            LangError::new(1, 1, format!("generated WGSL failed validation: {detail}"))
        })?;

    Ok(translation)
}

fn build_blob(translation: &Translation) -> Vec<u8> {
    let header_size = std::mem::size_of::<GdxShaderTranslationHeader>();
    let uniform_size = std::mem::size_of::<GdxShaderUniformInfo>();
    let texture_size = std::mem::size_of::<GdxShaderTextureInfo>();

    let uniforms_offset = header_size as u32;
    let textures_offset = uniforms_offset + (uniform_size * translation.uniforms.len()) as u32;
    let names_offset = textures_offset + (texture_size * translation.textures.len()) as u32;

    let mut names = Vec::new();
    let mut uniform_infos = Vec::with_capacity(translation.uniforms.len());
    for u in &translation.uniforms {
        let name_offset = names_offset + names.len() as u32;
        names.extend_from_slice(u.name.as_bytes());
        uniform_infos.push(GdxShaderUniformInfo {
            name_offset,
            name_len: u.name.len() as u32,
            type_code: u.ty.code(),
            offset: u.offset,
            size: u.size,
            array_size: u.array_size,
            flags: u.flags,
        });
    }

    let mut texture_infos = Vec::with_capacity(translation.textures.len());
    for t in &translation.textures {
        let name_offset = names_offset + names.len() as u32;
        names.extend_from_slice(t.name.as_bytes());
        texture_infos.push(GdxShaderTextureInfo {
            name_offset,
            name_len: t.name.len() as u32,
            type_code: t.ty.code(),
            group: t.group,
            binding: t.binding,
            sampler_binding: t.sampler_binding,
            flags: t.flags,
        });
    }

    let wgsl_offset = names_offset + names.len() as u32;
    let wgsl_bytes = translation.wgsl.as_bytes();
    let total_size = wgsl_offset + wgsl_bytes.len() as u32;

    let mut flags = 0u32;
    if translation.has_vertex {
        flags |= TRANSLATION_FLAG_HAS_VERTEX;
    }
    if translation.has_fragment {
        flags |= TRANSLATION_FLAG_HAS_FRAGMENT;
    }

    let header = GdxShaderTranslationHeader {
        total_size,
        wgsl_offset,
        wgsl_len: wgsl_bytes.len() as u32,
        names_offset,
        names_len: names.len() as u32,
        uniforms_offset,
        uniforms_count: translation.uniforms.len() as u32,
        textures_offset,
        textures_count: translation.textures.len() as u32,
        mode: match translation.mode {
            ShaderMode::CanvasItem => 0,
            ShaderMode::Spatial => 1,
            ShaderMode::Sky => 2,
            ShaderMode::Fog => 3,
            ShaderMode::Particles => 4,
        },
        render_flags: translation.render_flags,
        uniform_buffer_size: translation.uniform_buffer_size,
        flags,
    };

    let mut blob = Vec::with_capacity(total_size as usize);
    blob.extend_from_slice(unsafe {
        std::slice::from_raw_parts(
            &header as *const GdxShaderTranslationHeader as *const u8,
            header_size,
        )
    });
    for u in &uniform_infos {
        blob.extend_from_slice(unsafe {
            std::slice::from_raw_parts(u as *const GdxShaderUniformInfo as *const u8, uniform_size)
        });
    }
    for t in &texture_infos {
        blob.extend_from_slice(unsafe {
            std::slice::from_raw_parts(t as *const GdxShaderTextureInfo as *const u8, texture_size)
        });
    }
    blob.extend_from_slice(&names);
    blob.extend_from_slice(wgsl_bytes);
    blob
}

/// Translate Godot Shader Language source into a metadata blob.
///
/// The blob contains a [`GdxShaderTranslationHeader`], the uniform and texture
/// tables, the name bytes and the WGSL source. It is allocated on the heap
/// and released with [`gdx_shader_buffer_free`].
///
/// # Safety
/// `source` must be valid UTF-8 for `source_len` bytes. `out_blob` and
/// `out_len` must be valid, writable pointers.
#[no_mangle]
pub unsafe extern "C" fn gdx_shader_translate(
    source: *const u8,
    source_len: usize,
    caps_flags: u32,
    max_bind_groups: u32,
    max_uniform_size: u32,
    out_blob: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if source.is_null() || out_blob.is_null() || out_len.is_null() {
        return ShaderError::InvalidHandle as i32;
    }
    let bytes = unsafe { std::slice::from_raw_parts(source, source_len) };
    let source = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return ShaderError::ParseError as i32,
    };

    let caps = caps_from_flags(caps_flags, max_bind_groups, max_uniform_size);
    let translation = match translate_source(source, &caps) {
        Ok(t) => t,
        Err(e) => {
            gdx_core::log(&format!("gdx_shader: translation failed: {e}"));
            return ShaderError::ParseError as i32;
        }
    };

    let blob = build_blob(&translation);
    let len = blob.len();
    let boxed: Box<[u8]> = blob.into_boxed_slice();
    let ptr = Box::into_raw(boxed) as *mut u8;
    unsafe {
        *out_blob = ptr;
        *out_len = len;
    }
    ShaderError::Ok as i32
}

/// Translate Godot Shader Language source and cache the result on disk.
///
/// # Safety
/// Same requirements as [`gdx_shader_translate`].
#[no_mangle]
pub unsafe extern "C" fn gdx_shader_translate_cached(
    source: *const u8,
    source_len: usize,
    caps_flags: u32,
    max_bind_groups: u32,
    max_uniform_size: u32,
    engine_version: *const u8,
    engine_version_len: usize,
    out_blob: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if source.is_null() || out_blob.is_null() || out_len.is_null() || engine_version.is_null() {
        return ShaderError::InvalidHandle as i32;
    }
    let bytes = unsafe { std::slice::from_raw_parts(source, source_len) };
    let source = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return ShaderError::ParseError as i32,
    };
    let version_bytes = unsafe { std::slice::from_raw_parts(engine_version, engine_version_len) };
    let version = match std::str::from_utf8(version_bytes) {
        Ok(s) => s,
        Err(_) => return ShaderError::InvalidHandle as i32,
    };

    let caps_key = format!(
        "{caps_flags}:{max_bind_groups}:{max_uniform_size}:{}",
        caps_from_flags(caps_flags, max_bind_groups, max_uniform_size)
            .naga_capabilities()
            .bits()
    );
    let hash = hash_shader_source(source, version, &caps_key);
    if let Some(cached) = read_cache(&hash) {
        let len = cached.len();
        let boxed: Box<[u8]> = cached.into_boxed_slice();
        let ptr = Box::into_raw(boxed) as *mut u8;
        unsafe {
            *out_blob = ptr;
            *out_len = len;
        }
        return ShaderError::Ok as i32;
    }

    let rc = unsafe {
        gdx_shader_translate(
            source.as_ptr(),
            source.len(),
            caps_flags,
            max_bind_groups,
            max_uniform_size,
            out_blob,
            out_len,
        )
    };
    if rc == ShaderError::Ok as i32 {
        let blob = unsafe { std::slice::from_raw_parts(*out_blob, *out_len) };
        let _ = write_cache(&hash, blob);
    }
    rc
}

/// Free a buffer previously allocated by the shader converter.
///
/// # Safety
/// `ptr` must have been returned by a converter entry point with the same
/// `len`, and must not be used afterwards.
#[no_mangle]
pub unsafe extern "C" fn gdx_shader_buffer_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        drop(Vec::from_raw_parts(ptr, len, len));
    }
}

/// Convert legacy Vulkan-flavoured GLSL into WGSL.
///
/// Kept for engine-internal GLSL shaders; game shaders go through
/// [`gdx_shader_translate`] instead.
///
/// # Safety
/// `source` must be valid UTF-8 for `source_len` bytes.
#[no_mangle]
pub unsafe extern "C" fn gdx_shader_convert(
    source: *const u8,
    source_len: usize,
    stage: u32,
    _engine_version: *const u8,
    _engine_version_len: usize,
    out_wgsl: *mut *mut u8,
    out_wgsl_len: *mut usize,
) -> i32 {
    if source.is_null() || out_wgsl.is_null() || out_wgsl_len.is_null() {
        return ShaderError::InvalidHandle as i32;
    }
    let bytes = unsafe { std::slice::from_raw_parts(source, source_len) };
    let source = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return ShaderError::ParseError as i32,
    };
    let naga_stage = match stage {
        0 => naga::ShaderStage::Vertex,
        1 => naga::ShaderStage::Fragment,
        2 => naga::ShaderStage::Compute,
        _ => return ShaderError::InvalidHandle as i32,
    };

    let normalized = normalize_glsl(source, stage);
    let mut frontend = GlslFrontend::default();
    let options = GlslOptions {
        stage: naga_stage,
        defines: Default::default(),
    };
    let module = match frontend.parse(&options, &normalized) {
        Ok(m) => m,
        Err(e) => {
            gdx_core::log(&format!("gdx_shader: GLSL parse error: {e:?}"));
            return ShaderError::ParseError as i32;
        }
    };
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::all());
    let info = match validator.validate(&module) {
        Ok(info) => info,
        Err(e) => {
            gdx_core::log(&format!("gdx_shader: validation error: {e:?}"));
            return ShaderError::ValidationError as i32;
        }
    };
    let wgsl = match wgsl::write_string(&module, &info, wgsl::WriterFlags::empty()) {
        Ok(s) => s,
        Err(e) => {
            gdx_core::log(&format!("gdx_shader: WGSL emit error: {e:?}"));
            return ShaderError::WgslEmitError as i32;
        }
    };
    let len = wgsl.len();
    let boxed: Box<[u8]> = wgsl.into_bytes().into();
    let ptr = Box::into_raw(boxed) as *mut u8;
    unsafe {
        *out_wgsl = ptr;
        *out_wgsl_len = len;
    }
    ShaderError::Ok as i32
}

fn normalize_glsl(source: &str, stage: u32) -> String {
    let mut out = String::new();
    for line in source.lines() {
        let t = line.trim();
        if t.starts_with("#version") {
            out.push_str("#version 450\n");
            continue;
        }
        if t.starts_with("precision ") && t.ends_with(';') {
            continue;
        }
        let mut l = line.to_string();
        if l.contains("push_constant") {
            l = l.replace("layout(push_constant)", "layout(set = 0, binding = 0)");
            l = l.replace("layout(push_constant,", "layout(set = 0, binding = 0,");
        }
        l = l.replace("attribute ", "in ");
        l = l.replace("varying ", if stage == 0 { "out " } else { "in " });
        l = l.replace("texture2D(", "texture(");
        l = l.replace("textureCube(", "texture(");
        out.push_str(&l);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps() -> ShaderCaps {
        ShaderCaps::default()
    }

    #[test]
    fn translates_canvas_item_shader() {
        let source = r#"
shader_type canvas_item;
render_mode blend_mix, unshaded;

uniform sampler2D tex : source_color, filter_linear_mipmap;
uniform float amount : hint_range(0.0, 1.0) = 0.5;
uniform vec4 tint : source_color = vec4(1.0);

varying vec2 local_uv;

void fragment() {
    vec4 c = texture(tex, UV) * tint;
    COLOR = vec4(c.rgb, c.a * amount);
}
"#;
        let t = translate_source(source, &caps()).expect("translation failed");
        assert!(t.wgsl.contains("@fragment"));
        assert!(t.wgsl.contains("@vertex"));
        assert!(t
            .wgsl
            .contains("@group(2) @binding(2) var tex: texture_2d<f32>;"));
        assert_eq!(t.textures.len(), 2);
        assert_eq!(t.uniforms.len(), 2);
        assert!(t.uniform_buffer_size >= 32);
    }

    #[test]
    fn translates_for_loop_with_typed_declaration() {
        let source = r#"
shader_type canvas_item;

void fragment() {
    vec4 base = vec4(1.0);
    for (int i = 0; i < 3; i++) {
        base.rgb *= 0.5;
    }
    COLOR = base;
}
"#;
        let t = translate_source(source, &caps()).expect("translation failed");
        assert!(t.wgsl.contains("for ("), "loop missing: {}", t.wgsl);
        // WGSL cannot assign to a multi-component swizzle, so the emitter
        // rewrites the assignment through a copy of the base vector.
        assert!(
            t.wgsl.contains("gd_tmp_1 = vec4<f32>"),
            "swizzle rewrite missing: {}",
            t.wgsl
        );
    }

    #[test]
    fn translates_spatial_shader_with_functions() {
        let source = r#"
shader_type spatial;

uniform vec3 base_color : source_color;

float luminance(vec3 c) {
    return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

void fragment() {
    ALBEDO = vec4(base_color * luminance(base_color), 1.0);
}
"#;
        let t = translate_source(source, &caps()).expect("translation failed");
        assert!(t.wgsl.contains("fn user_luminance_fs"));
        assert!(t.wgsl.contains("dot("));
    }

    #[test]
    fn reports_parse_errors_with_line_numbers() {
        let source = "shader_type canvas_item;\nvoid fragment() { COLOR = ; }\n";
        let err = translate_source(source, &caps()).unwrap_err();
        assert!(err.line >= 2);
    }

    #[test]
    fn rejects_unknown_shader_type() {
        let source = "shader_type nope;\n";
        let err = translate_source(source, &caps()).unwrap_err();
        assert!(err.message.contains("unknown shader type"));
    }

    #[test]
    fn texture_inside_branch_stays_valid() {
        let source = r#"
shader_type canvas_item;
uniform sampler2D tex;
void fragment() {
    if (COLOR.a > 0.5) {
        COLOR = texture(tex, UV);
    } else {
        COLOR = vec4(0.0);
    }
}
"#;
        let t = translate_source(source, &caps()).expect("translation failed");
        assert!(t.wgsl.contains("textureSampleLevel"));
    }

    #[test]
    fn uniform_layout_is_std140_aligned() {
        let source = r#"
shader_type canvas_item;
uniform float a;
uniform vec2 b;
uniform vec3 c;
uniform vec4 d;
void fragment() { COLOR = vec4(a, b.x, c.y, d.w); }
"#;
        let t = translate_source(source, &caps()).expect("translation failed");
        let a = t.uniforms.iter().find(|u| u.name == "a").unwrap();
        let b = t.uniforms.iter().find(|u| u.name == "b").unwrap();
        let c = t.uniforms.iter().find(|u| u.name == "c").unwrap();
        let d = t.uniforms.iter().find(|u| u.name == "d").unwrap();
        assert_eq!(a.offset, 0);
        assert_eq!(b.offset, 8);
        assert_eq!(c.offset, 16);
        assert_eq!(d.offset, 32);
    }

    #[test]
    fn blob_contains_header_and_wgsl() {
        let source = "shader_type canvas_item;\nvoid fragment() { COLOR = vec4(1.0); }\n";
        let caps = caps();
        let translation = translate_source(source, &caps).unwrap();
        let blob = build_blob(&translation);
        let header_size = std::mem::size_of::<GdxShaderTranslationHeader>();
        let header =
            unsafe { std::ptr::read_unaligned(blob.as_ptr() as *const GdxShaderTranslationHeader) };
        assert_eq!(header.total_size as usize, blob.len());
        let wgsl =
            &blob[header.wgsl_offset as usize..(header.wgsl_offset + header.wgsl_len) as usize];
        assert!(std::str::from_utf8(wgsl).unwrap().contains("@fragment"));
        assert!(header_size > 0);
    }

    #[test]
    fn legacy_glsl_path_still_works() {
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
                0,
                b"4.1.4".as_ptr(),
                5,
                &mut out_ptr,
                &mut out_len,
            )
        };
        assert_eq!(rc, ShaderError::Ok as i32);
        assert!(!out_ptr.is_null());
        unsafe { gdx_shader_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn cache_round_trip() {
        let source = "void main() {}";
        let h = hash_shader_source(source, "4.1.4", "caps");
        let _ = write_cache(&h, b"cached bytes");
        let cached = read_cache(&h);
        assert_eq!(cached, Some(b"cached bytes".to_vec()));
        let _ = std::fs::remove_file(cache_dir().join(format!("{}.bin", cache_filename(&h))));
    }

    #[test]
    fn null_source_rejected() {
        let mut out: *mut u8 = std::ptr::null_mut();
        let mut len: usize = 0;
        let rc =
            unsafe { gdx_shader_translate(std::ptr::null(), 0, 0, 4, 16384, &mut out, &mut len) };
        assert_eq!(rc, ShaderError::InvalidHandle as i32);
    }
}
