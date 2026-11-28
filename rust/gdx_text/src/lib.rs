//! Text shaping and glyph rasterization. Phase 5.
//!
//! Shaping uses `rustybuzz` (a Rust port of HarfBuzz); rasterization uses
//! `swash`. Only POD structs and opaque handles cross the FFI.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Error codes for the text layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum TextError {
    Ok = 0,
    InvalidHandle = -1,
    InvalidFont = -2,
    BufferTooSmall = -3,
    RasterizeFailed = -4,
    AtlasFull = -5,
}

/// A single shaped glyph (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct ShapedGlyph {
    /// Glyph index in the font.
    pub glyph_id: u32,
    /// Byte offset of the originating character in the UTF-8 input.
    pub cluster: u32,
    /// Horizontal advance in pixels.
    pub x_advance: f32,
    /// Vertical advance in pixels.
    pub y_advance: f32,
    /// Horizontal offset in pixels.
    pub x_offset: f32,
    /// Vertical offset in pixels.
    pub y_offset: f32,
}

/// Placement of a rasterized glyph bitmap (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct GlyphBitmapInfo {
    /// Bitmap width in pixels.
    pub width: u32,
    /// Bitmap height in pixels.
    pub height: u32,
    /// Left bearing relative to the pen position.
    pub left: i32,
    /// Top bearing relative to the baseline.
    pub top: i32,
}

/// Scaled font metrics (POD), all values in pixels.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct FontMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub line_gap: f32,
    pub units_per_em: f32,
}

/// Stored font data keyed by opaque handle.
struct FontData {
    data: Vec<u8>,
}

type FontMap = HashMap<u64, FontData>;

static FONTS: OnceLock<Mutex<FontMap>> = OnceLock::new();

fn fonts() -> &'static Mutex<FontMap> {
    FONTS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_FONT_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_font_handle() -> u64 {
    NEXT_FONT_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Load a font from memory. Returns a handle, or 0 if the data is not a
/// usable font.
/// # Safety
/// `data` must be valid for `len` bytes.
pub unsafe extern "C" fn gfx_text_font_create(data: *const u8, len: usize) -> u64 {
    if data.is_null() || len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    if rustybuzz::Face::from_slice(bytes, 0).is_none() {
        return 0;
    }
    if swash::FontRef::from_index(bytes, 0).is_none() {
        return 0;
    }
    let handle = next_font_handle();
    fonts().lock().unwrap().insert(
        handle,
        FontData {
            data: bytes.to_vec(),
        },
    );
    handle
}

/// Destroy a font handle.
/// # Safety
/// `handle` must have been returned by `gfx_text_font_create`.
pub unsafe extern "C" fn gfx_text_font_destroy(handle: u64) {
    fonts().lock().unwrap().remove(&handle);
}

/// Shape a UTF-8 string at the given pixel size.
/// Writes at most `max_glyphs` entries to `out_glyphs` and returns the number
/// written. Returns a negative `TextError` on failure.
/// # Safety
/// `utf8` must be valid for `len` bytes; `out_glyphs` must be valid for
/// `max_glyphs` entries.
pub unsafe extern "C" fn gfx_text_shape(
    handle: u64,
    utf8: *const u8,
    len: usize,
    px_size: f32,
    out_glyphs: *mut ShapedGlyph,
    max_glyphs: u32,
) -> i32 {
    if out_glyphs.is_null() || max_glyphs == 0 {
        return TextError::BufferTooSmall as i32;
    }
    if !px_size.is_finite() || px_size <= 0.0 {
        return TextError::InvalidFont as i32;
    }
    if utf8.is_null() && len != 0 {
        return TextError::InvalidFont as i32;
    }

    let fonts = match fonts().lock() {
        Ok(f) => f,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    let font = match fonts.get(&handle) {
        Some(f) => f,
        None => return TextError::InvalidHandle as i32,
    };
    let face = match rustybuzz::Face::from_slice(&font.data, 0) {
        Some(f) => f,
        None => return TextError::InvalidFont as i32,
    };

    let text = if len == 0 {
        ""
    } else {
        match std::str::from_utf8(unsafe { std::slice::from_raw_parts(utf8, len) }) {
            Ok(s) => s,
            Err(_) => return TextError::InvalidFont as i32,
        }
    };

    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    let shaped = rustybuzz::shape(&face, &[], buffer);

    let scale = px_size / face.units_per_em() as f32;
    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();
    let count = infos.len().min(positions.len()).min(max_glyphs as usize);

    let out = unsafe { std::slice::from_raw_parts_mut(out_glyphs, count) };
    for (i, slot) in out.iter_mut().enumerate() {
        let info = &infos[i];
        let pos = &positions[i];
        *slot = ShapedGlyph {
            glyph_id: info.glyph_id,
            cluster: info.cluster,
            x_advance: pos.x_advance as f32 * scale,
            y_advance: pos.y_advance as f32 * scale,
            x_offset: pos.x_offset as f32 * scale,
            y_offset: pos.y_offset as f32 * scale,
        };
    }
    count as i32
}

/// Rasterize one glyph as an 8-bit alpha bitmap.
/// On success writes the bitmap to `out_bitmap` (must be valid for
/// `max_len` bytes) and fills `out_info`, returning the number of bytes
/// written. Returns a negative `TextError` on failure.
/// # Safety
/// `out_bitmap` must be valid for `max_len` bytes; `out_info` must be a valid
/// writable pointer.
pub unsafe extern "C" fn gfx_text_glyph_rasterize(
    handle: u64,
    glyph_id: u32,
    px_size: f32,
    out_bitmap: *mut u8,
    max_len: usize,
    out_info: *mut GlyphBitmapInfo,
) -> i32 {
    if out_bitmap.is_null() || out_info.is_null() {
        return TextError::BufferTooSmall as i32;
    }
    if !px_size.is_finite() || px_size <= 0.0 {
        return TextError::InvalidFont as i32;
    }

    let fonts = match fonts().lock() {
        Ok(f) => f,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    let font = match fonts.get(&handle) {
        Some(f) => f,
        None => return TextError::InvalidHandle as i32,
    };
    let font_ref = match swash::FontRef::from_index(&font.data, 0) {
        Some(f) => f,
        None => return TextError::InvalidFont as i32,
    };

    let mut context = swash::scale::ScaleContext::new();
    let mut scaler = context.builder(font_ref).size(px_size).hint(true).build();
    let image = match swash::scale::Render::new(&[swash::scale::Source::Outline])
        .format(swash::zeno::Format::Alpha)
        .render(&mut scaler, glyph_id as u16)
    {
        Some(img) => img,
        None => return TextError::RasterizeFailed as i32,
    };

    let info = GlyphBitmapInfo {
        width: image.placement.width,
        height: image.placement.height,
        left: image.placement.left,
        top: image.placement.top,
    };
    let len = image.data.len();
    if len > max_len {
        return TextError::BufferTooSmall as i32;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(image.data.as_ptr(), out_bitmap, len);
        *out_info = info;
    }
    len as i32
}

/// Get scaled font metrics.
/// # Safety
/// `out_metrics` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_text_font_metrics(
    handle: u64,
    px_size: f32,
    out_metrics: *mut FontMetrics,
) -> i32 {
    if out_metrics.is_null() {
        return TextError::BufferTooSmall as i32;
    }
    if !px_size.is_finite() || px_size <= 0.0 {
        return TextError::InvalidFont as i32;
    }

    let fonts = match fonts().lock() {
        Ok(f) => f,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    let font = match fonts.get(&handle) {
        Some(f) => f,
        None => return TextError::InvalidHandle as i32,
    };
    let font_ref = match swash::FontRef::from_index(&font.data, 0) {
        Some(f) => f,
        None => return TextError::InvalidFont as i32,
    };

    let metrics = font_ref.metrics(&[]).scale(px_size);
    unsafe {
        *out_metrics = FontMetrics {
            ascent: metrics.ascent,
            descent: metrics.descent,
            line_gap: metrics.leading,
            units_per_em: metrics.units_per_em as f32,
        };
    }
    TextError::Ok as i32
}

// ---------------------------------------------------------------------------
// Glyph atlas: shelf packing of rasterized glyphs into one 8-bit alpha
// texture, cached by (font, glyph, px_size). Avoids re-rasterizing glyphs
// every frame.
// ---------------------------------------------------------------------------

/// A glyph packed into the atlas (POD). UVs are normalized [0, 1].
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct AtlasGlyph {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
}

/// Cache key: font handle, glyph id, and the bit pattern of the pixel size.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: u64,
    glyph_id: u32,
    px_bits: u32,
}

struct Atlas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    cursor_x: u32,
    cursor_y: u32,
    row_height: u32,
    dirty: bool,
    glyphs: HashMap<GlyphKey, AtlasGlyph>,
}

type AtlasMap = HashMap<u64, Atlas>;

static ATLASES: OnceLock<Mutex<AtlasMap>> = OnceLock::new();

fn atlases() -> &'static Mutex<AtlasMap> {
    ATLASES.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_ATLAS_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_atlas_handle() -> u64 {
    NEXT_ATLAS_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Padding between glyphs in the atlas, in pixels.
const ATLAS_PADDING: u32 = 1;

/// Create a glyph atlas of `width` x `height` (8-bit alpha).
/// # Safety
/// Caller must eventually call `gfx_text_atlas_destroy`.
pub unsafe extern "C" fn gfx_text_atlas_create(width: u32, height: u32) -> u64 {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return 0;
    }
    let handle = next_atlas_handle();
    atlases().lock().unwrap().insert(
        handle,
        Atlas {
            width,
            height,
            pixels: vec![0; width as usize * height as usize],
            cursor_x: 0,
            cursor_y: 0,
            row_height: 0,
            dirty: false,
            glyphs: HashMap::new(),
        },
    );
    handle
}

/// Destroy a glyph atlas.
/// # Safety
/// `handle` must have been returned by `gfx_text_atlas_create`.
pub unsafe extern "C" fn gfx_text_atlas_destroy(handle: u64) {
    atlases().lock().unwrap().remove(&handle);
}

/// Reset an atlas to empty (e.g. after the texture was uploaded).
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_text_atlas_clear(handle: u64) -> i32 {
    let mut atlases = match atlases().lock() {
        Ok(a) => a,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    match atlases.get_mut(&handle) {
        Some(atlas) => {
            atlas.pixels.fill(0);
            atlas.cursor_x = 0;
            atlas.cursor_y = 0;
            atlas.row_height = 0;
            atlas.dirty = false;
            atlas.glyphs.clear();
            TextError::Ok as i32
        }
        None => TextError::InvalidHandle as i32,
    }
}

/// Get (rasterizing and packing on first use) a glyph in the atlas.
/// Returns 1 if the glyph was newly rasterized, 0 if it was already cached,
/// or a negative `TextError` on failure.
/// # Safety
/// `out_glyph` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_text_atlas_get_glyph(
    atlas_handle: u64,
    font_handle: u64,
    glyph_id: u32,
    px_size: f32,
    out_glyph: *mut AtlasGlyph,
) -> i32 {
    if out_glyph.is_null() || !px_size.is_finite() || px_size <= 0.0 {
        return TextError::InvalidFont as i32;
    }

    let key = GlyphKey {
        font: font_handle,
        glyph_id,
        px_bits: px_size.to_bits(),
    };

    // Fast path: already cached.
    {
        let atlases = match atlases().lock() {
            Ok(a) => a,
            Err(_) => return TextError::InvalidHandle as i32,
        };
        let atlas = match atlases.get(&atlas_handle) {
            Some(a) => a,
            None => return TextError::InvalidHandle as i32,
        };
        if let Some(glyph) = atlas.glyphs.get(&key) {
            unsafe { *out_glyph = *glyph };
            return 0;
        }
    }

    // Rasterize outside the atlas lock (the rasterizer takes the font lock).
    let mut bitmap = vec![0u8; 512 * 512];
    let mut info = GlyphBitmapInfo {
        width: 0,
        height: 0,
        left: 0,
        top: 0,
    };
    let written = unsafe {
        gfx_text_glyph_rasterize(
            font_handle,
            glyph_id,
            px_size,
            bitmap.as_mut_ptr(),
            bitmap.len(),
            &mut info,
        )
    };
    if written < 0 {
        return written;
    }
    let len = written as usize;

    let mut atlases = match atlases().lock() {
        Ok(a) => a,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    let atlas = match atlases.get_mut(&atlas_handle) {
        Some(a) => a,
        None => return TextError::InvalidHandle as i32,
    };

    // Another thread may have inserted the glyph while we rasterized.
    if let Some(glyph) = atlas.glyphs.get(&key) {
        unsafe { *out_glyph = *glyph };
        return 0;
    }

    let (w, h) = (info.width, info.height);
    let (x, y) = if w == 0 || h == 0 {
        (0, 0)
    } else {
        let mut x = atlas.cursor_x;
        let mut y = atlas.cursor_y;
        let mut row_height = atlas.row_height;
        if x + w > atlas.width {
            x = 0;
            y += row_height + ATLAS_PADDING;
            row_height = 0;
        }
        if y + h > atlas.height {
            return TextError::AtlasFull as i32;
        }
        atlas.cursor_x = x + w + ATLAS_PADDING;
        atlas.cursor_y = y;
        atlas.row_height = row_height.max(h);
        (x, y)
    };

    if len > 0 {
        for row in 0..h as usize {
            let src = row * w as usize;
            let dst = (y as usize + row) * atlas.width as usize + x as usize;
            atlas.pixels[dst..dst + w as usize].copy_from_slice(&bitmap[src..src + w as usize]);
        }
        atlas.dirty = true;
    }

    let inv_w = 1.0 / atlas.width as f32;
    let inv_h = 1.0 / atlas.height as f32;
    let glyph = AtlasGlyph {
        u0: x as f32 * inv_w,
        v0: y as f32 * inv_h,
        u1: (x + w) as f32 * inv_w,
        v1: (y + h) as f32 * inv_h,
        width: w,
        height: h,
        left: info.left,
        top: info.top,
    };
    atlas.glyphs.insert(key, glyph);
    unsafe { *out_glyph = glyph };
    1
}

/// Copy the atlas pixel data out (8-bit alpha, `width * height` bytes).
/// Returns the number of bytes written, or a negative `TextError`.
/// # Safety
/// `out_data` must be valid for `max_len` bytes.
pub unsafe extern "C" fn gfx_text_atlas_data(
    handle: u64,
    out_data: *mut u8,
    max_len: usize,
) -> i32 {
    if out_data.is_null() {
        return TextError::BufferTooSmall as i32;
    }
    let atlases = match atlases().lock() {
        Ok(a) => a,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    let atlas = match atlases.get(&handle) {
        Some(a) => a,
        None => return TextError::InvalidHandle as i32,
    };
    if max_len < atlas.pixels.len() {
        return TextError::BufferTooSmall as i32;
    }
    unsafe {
        std::ptr::copy_nonoverlapping(atlas.pixels.as_ptr(), out_data, atlas.pixels.len());
    }
    atlas.pixels.len() as i32
}

/// Get atlas dimensions and whether it changed since the last upload.
/// Returns 1 if dirty, 0 if clean, or a negative `TextError`.
/// # Safety
/// `out_width` and `out_height` must be valid writable pointers.
pub unsafe extern "C" fn gfx_text_atlas_state(
    handle: u64,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    if out_width.is_null() || out_height.is_null() {
        return TextError::BufferTooSmall as i32;
    }
    let atlases = match atlases().lock() {
        Ok(a) => a,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    match atlases.get(&handle) {
        Some(atlas) => {
            unsafe {
                *out_width = atlas.width;
                *out_height = atlas.height;
            }
            atlas.dirty as i32
        }
        None => TextError::InvalidHandle as i32,
    }
}

/// Clear the dirty flag after uploading the atlas texture.
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_text_atlas_mark_clean(handle: u64) -> i32 {
    let mut atlases = match atlases().lock() {
        Ok(a) => a,
        Err(_) => return TextError::InvalidHandle as i32,
    };
    match atlases.get_mut(&handle) {
        Some(atlas) => {
            atlas.dirty = false;
            TextError::Ok as i32
        }
        None => TextError::InvalidHandle as i32,
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    fn test_font() -> Option<Vec<u8>> {
        const CANDIDATES: &[&str] = &[
            "/system/fonts/Roboto-Regular.ttf",
            "/data/data/com.termux/files/usr/share/fonts/TTF/DejaVuSansCondensed.ttf",
        ];
        CANDIDATES.iter().find_map(|p| std::fs::read(p).ok())
    }

    #[test]
    fn invalid_font_rejected() {
        let junk = [0u8; 64];
        assert_eq!(
            unsafe { gfx_text_font_create(junk.as_ptr(), junk.len()) },
            0
        );
        assert_eq!(unsafe { gfx_text_font_create(std::ptr::null(), 0) }, 0);
    }

    #[test]
    fn shape_and_rasterize() {
        let Some(data) = test_font() else {
            eprintln!("no test font found, skipping");
            return;
        };
        let handle = unsafe { gfx_text_font_create(data.as_ptr(), data.len()) };
        assert_ne!(handle, 0);

        let text = "Hello";
        let mut glyphs = [ShapedGlyph {
            glyph_id: 0,
            cluster: 0,
            x_advance: 0.0,
            y_advance: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
        }; 16];
        let count = unsafe {
            gfx_text_shape(
                handle,
                text.as_ptr(),
                text.len(),
                16.0,
                glyphs.as_mut_ptr(),
                glyphs.len() as u32,
            )
        };
        assert_eq!(count, 5);
        assert!(glyphs[0].x_advance > 0.0);
        assert_eq!(glyphs[0].cluster, 0);

        let mut bitmap = vec![0u8; 64 * 64];
        let mut info = GlyphBitmapInfo {
            width: 0,
            height: 0,
            left: 0,
            top: 0,
        };
        let written = unsafe {
            gfx_text_glyph_rasterize(
                handle,
                glyphs[0].glyph_id,
                16.0,
                bitmap.as_mut_ptr(),
                bitmap.len(),
                &mut info,
            )
        };
        assert!(written > 0, "rasterize failed: {written}");
        assert_eq!(written as usize, info.width as usize * info.height as usize);
        assert!(bitmap.iter().any(|&b| b > 0));

        let mut metrics = FontMetrics {
            ascent: 0.0,
            descent: 0.0,
            line_gap: 0.0,
            units_per_em: 0.0,
        };
        assert_eq!(
            unsafe { gfx_text_font_metrics(handle, 16.0, &mut metrics) },
            TextError::Ok as i32
        );
        assert!(metrics.ascent > 0.0);
        assert!(metrics.units_per_em > 0.0);

        unsafe { gfx_text_font_destroy(handle) };
        assert_eq!(
            unsafe {
                gfx_text_shape(
                    handle,
                    text.as_ptr(),
                    text.len(),
                    16.0,
                    glyphs.as_mut_ptr(),
                    16,
                )
            },
            TextError::InvalidHandle as i32
        );
    }

    #[test]
    fn buffer_too_small() {
        let Some(data) = test_font() else {
            eprintln!("no test font found, skipping");
            return;
        };
        let handle = unsafe { gfx_text_font_create(data.as_ptr(), data.len()) };
        assert_ne!(handle, 0);

        let text = "Hello";
        let mut glyph = ShapedGlyph {
            glyph_id: 0,
            cluster: 0,
            x_advance: 0.0,
            y_advance: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
        };
        assert_eq!(
            unsafe { gfx_text_shape(handle, text.as_ptr(), text.len(), 16.0, &mut glyph, 1) },
            1
        );

        let mut bitmap = [0u8; 2];
        let mut info = GlyphBitmapInfo {
            width: 0,
            height: 0,
            left: 0,
            top: 0,
        };
        assert_eq!(
            unsafe {
                gfx_text_glyph_rasterize(
                    handle,
                    glyph.glyph_id,
                    16.0,
                    bitmap.as_mut_ptr(),
                    bitmap.len(),
                    &mut info,
                )
            },
            TextError::BufferTooSmall as i32
        );

        unsafe { gfx_text_font_destroy(handle) };
    }

    #[test]
    fn atlas_caches_glyphs() {
        let Some(data) = test_font() else {
            eprintln!("no test font found, skipping");
            return;
        };
        let font = unsafe { gfx_text_font_create(data.as_ptr(), data.len()) };
        assert_ne!(font, 0);

        let atlas = unsafe { gfx_text_atlas_create(256, 256) };
        assert_ne!(atlas, 0);

        let mut first = AtlasGlyph {
            u0: 0.0,
            v0: 0.0,
            u1: 0.0,
            v1: 0.0,
            width: 0,
            height: 0,
            left: 0,
            top: 0,
        };
        // 'A' at 16px.
        let mut glyphs = [ShapedGlyph {
            glyph_id: 0,
            cluster: 0,
            x_advance: 0.0,
            y_advance: 0.0,
            x_offset: 0.0,
            y_offset: 0.0,
        }; 4];
        let count = unsafe {
            gfx_text_shape(
                font,
                b"A".as_ptr(),
                1,
                16.0,
                glyphs.as_mut_ptr(),
                glyphs.len() as u32,
            )
        };
        assert_eq!(count, 1);

        let r =
            unsafe { gfx_text_atlas_get_glyph(atlas, font, glyphs[0].glyph_id, 16.0, &mut first) };
        assert_eq!(r, 1, "first call must rasterize");
        assert!(first.width > 0 && first.height > 0);
        assert!(first.u1 > first.u0 && first.v1 > first.v0);

        let mut second = first;
        let r =
            unsafe { gfx_text_atlas_get_glyph(atlas, font, glyphs[0].glyph_id, 16.0, &mut second) };
        assert_eq!(r, 0, "second call must hit the cache");
        assert_eq!(first, second);

        let mut w = 0;
        let mut h = 0;
        assert_eq!(unsafe { gfx_text_atlas_state(atlas, &mut w, &mut h) }, 1);
        assert_eq!((w, h), (256, 256));

        let mut pixels = vec![0u8; 256 * 256];
        let written = unsafe { gfx_text_atlas_data(atlas, pixels.as_mut_ptr(), pixels.len()) };
        assert_eq!(written as usize, pixels.len());
        assert!(pixels.iter().any(|&b| b > 0));

        assert_eq!(
            unsafe { gfx_text_atlas_mark_clean(atlas) },
            TextError::Ok as i32
        );
        assert_eq!(unsafe { gfx_text_atlas_state(atlas, &mut w, &mut h) }, 0);

        unsafe {
            gfx_text_atlas_destroy(atlas);
            gfx_text_font_destroy(font);
        }
    }

    #[test]
    fn atlas_invalid_handles() {
        let mut glyph = AtlasGlyph {
            u0: 0.0,
            v0: 0.0,
            u1: 0.0,
            v1: 0.0,
            width: 0,
            height: 0,
            left: 0,
            top: 0,
        };
        assert_eq!(
            unsafe { gfx_text_atlas_get_glyph(9999, 9999, 1, 16.0, &mut glyph) },
            TextError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_text_atlas_clear(9999) },
            TextError::InvalidHandle as i32
        );
    }
}
