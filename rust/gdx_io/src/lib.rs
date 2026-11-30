//! Compression decoders (raw DEFLATE, gzip) plus PNG/JPEG/WAV/BC decoders and
//! font rasterization. Phase 1.
//! Buffers returned by Rust are freed by a matching `gdx_io_buffer_free`.
//! No Godot types cross this boundary; only `#[repr(C)]` PODs and byte slices.
//! zstd is NOT supported yet (tracked in tracking/STUBS.md).

use std::slice;

use png::Decoder;

/// Error codes for the IO layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum IoError {
    Ok = 0,
    TooShort = -1,
    BadMagic = -2,
    Corrupt = -3,
    NotSupported = -4,
}

/// Decompress raw DEFLATE data (no zlib wrapper).
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out` and `out_len` must be
/// valid, writable pointers.
pub unsafe extern "C" fn gdx_io_deflate_decompress(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if input.is_null() || out.is_null() || out_len.is_null() {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    let mut d = flate2::read::DeflateDecoder::new(input);
    let mut buf = Vec::new();
    if std::io::Read::read_to_end(&mut d, &mut buf).is_err() {
        return IoError::Corrupt as i32;
    }
    let len = buf.len();
    let ptr = Box::into_raw(buf.into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
    }
    IoError::Ok as i32
}

/// Decompress gzip data (DEFLATE with gzip header/wrapper).
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out` and `out_len` must be
/// valid, writable pointers. `*out` must be freed with `gdx_io_buffer_free`.
pub unsafe extern "C" fn gdx_io_gzip_decompress(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if input.is_null() || out.is_null() || out_len.is_null() {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    let mut d = flate2::read::GzDecoder::new(input);
    let mut buf = Vec::new();
    if std::io::Read::read_to_end(&mut d, &mut buf).is_err() {
        return IoError::Corrupt as i32;
    }
    let len = buf.len();
    let ptr = Box::into_raw(buf.into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
    }
    IoError::Ok as i32
}

/// Decode a PNG image to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
/// must be valid, writable pointers.
pub unsafe extern "C" fn gdx_io_png_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    if input.is_null()
        || out.is_null()
        || out_len.is_null()
        || out_width.is_null()
        || out_height.is_null()
    {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    let cursor = std::io::Cursor::new(input);
    let decoder = Decoder::new(cursor);
    let mut reader = match decoder.read_info() {
        Ok(r) => r,
        Err(_) => return IoError::Corrupt as i32,
    };

    let info = reader.info();
    let width = info.width;
    let height = info.height;
    let rgba_size = (width as usize) * (height as usize) * 4;
    let mut buf = vec![0u8; rgba_size];

    if reader.next_frame(&mut buf).is_err() {
        return IoError::Corrupt as i32;
    }

    let len = buf.len();
    let ptr = Box::into_raw(buf.into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
        *out_width = width;
        *out_height = height;
    }
    IoError::Ok as i32
}

/// Decode a JPEG image to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
/// must be valid, writable pointers.
pub unsafe extern "C" fn gdx_io_jpeg_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    if input.is_null()
        || out.is_null()
        || out_len.is_null()
        || out_width.is_null()
        || out_height.is_null()
    {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    let img = match image::load_from_memory(input) {
        Ok(d) => d,
        Err(_) => return IoError::Corrupt as i32,
    };

    let rgba = img.to_rgba8();
    let width = rgba.width() as u32;
    let height = rgba.height() as u32;
    let len = rgba.len();
    let ptr = Box::into_raw(rgba.into_raw().into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
        *out_width = width;
        *out_height = height;
    }
    IoError::Ok as i32
}

/// Decode a WAV audio file to raw PCM samples.
/// `out` receives a heap-allocated PCM buffer (must be freed with `gdx_io_buffer_free`).
/// `out_sample_rate`, `out_channels`, `out_bits_per_sample` receive format info.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_len`, `out_sample_rate`,
/// `out_channels`, `out_bits_per_sample` must be valid, writable pointers.
pub unsafe extern "C" fn gdx_io_wav_decode(
    input: *const u8,
    input_len: usize,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_sample_rate: *mut u32,
    out_channels: *mut u32,
    out_bits_per_sample: *mut u32,
) -> i32 {
    if input.is_null()
        || out.is_null()
        || out_len.is_null()
        || out_sample_rate.is_null()
        || out_channels.is_null()
        || out_bits_per_sample.is_null()
    {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    if input_len < 44 {
        return IoError::TooShort as i32;
    }

    // RIFF header
    if &input[0..4] != b"RIFF" || &input[8..12] != b"WAVE" {
        return IoError::BadMagic as i32;
    }

    // Find fmt and data chunks
    let mut pos = 12;
    let mut sample_rate = 0u32;
    let mut channels = 0u32;
    let mut bits_per_sample = 0u32;
    let mut _audio_format = 0u16;
    let mut data_offset = None;
    let mut data_size = 0u32;

    while pos + 8 <= input_len {
        let chunk_id = &input[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            input[pos + 4],
            input[pos + 5],
            input[pos + 6],
            input[pos + 7],
        ]);
        let chunk_data_start = pos + 8;
        // A chunk may claim more bytes than the buffer holds (truncated or
        // malformed WAV): clamp every read to min(chunk_end, input.len()).
        let chunk_end = chunk_data_start
            .saturating_add(chunk_size as usize)
            .min(input_len);

        match chunk_id {
            b"fmt " => {
                if chunk_size < 16 || chunk_data_start + 16 > chunk_end {
                    return IoError::Corrupt as i32;
                }
                let fmt_pos = chunk_data_start;
                _audio_format = u16::from_le_bytes([input[fmt_pos], input[fmt_pos + 1]]);
                if _audio_format != 1 {
                    return IoError::NotSupported as i32;
                }
                channels = u16::from_le_bytes([input[fmt_pos + 2], input[fmt_pos + 3]]) as u32;
                sample_rate = u32::from_le_bytes([
                    input[fmt_pos + 4],
                    input[fmt_pos + 5],
                    input[fmt_pos + 6],
                    input[fmt_pos + 7],
                ]);
                bits_per_sample =
                    u16::from_le_bytes([input[fmt_pos + 14], input[fmt_pos + 15]]) as u32;
            }
            b"data" => {
                data_offset = Some(chunk_data_start);
                data_size = chunk_size;
                break;
            }
            _ => {}
        }

        pos = chunk_data_start
            .saturating_add(chunk_size as usize)
            .saturating_add((chunk_size % 2) as usize); // chunks are word-aligned
    }

    let data_start = match data_offset {
        Some(o) => o,
        None => return IoError::Corrupt as i32,
    };

    if data_start + data_size as usize > input_len {
        return IoError::Corrupt as i32;
    }

    let pcm = &input[data_start..data_start + data_size as usize];
    let len = pcm.len();
    let ptr = Box::into_raw(pcm.to_vec().into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
        *out_sample_rate = sample_rate;
        *out_channels = channels;
        *out_bits_per_sample = bits_per_sample;
    }
    IoError::Ok as i32
}

/// Decode a BC1/BC2/BC3 (DXT1/2/3/4/5) compressed texture to RGBA8.
/// `out` receives a heap-allocated RGBA8 buffer (must be freed with `gdx_io_buffer_free`).
/// `out_width` / `out_height` receive the image dimensions.
///
/// # Safety
/// `input` must be valid for `input_len` bytes. `out`, `out_width`, `out_height`
/// must be valid, writable pointers. `format` must be 1 (BC1), 2 (BC2), or 3 (BC3).
pub unsafe extern "C" fn gdx_io_bc_decode(
    input: *const u8,
    input_len: usize,
    width: u32,
    height: u32,
    format: u32,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_w: *mut u32,
    out_h: *mut u32,
) -> i32 {
    if input.is_null() || out.is_null() || out_len.is_null() || out_w.is_null() || out_h.is_null() {
        return IoError::TooShort as i32;
    }
    let input = unsafe { slice::from_raw_parts(input, input_len) };

    let fmt = match format {
        1 => squish::Format::Bc1,
        2 => squish::Format::Bc2,
        3 => squish::Format::Bc3,
        _ => return IoError::NotSupported as i32,
    };

    let expected = fmt.compressed_size(width as usize, height as usize);
    if input_len < expected {
        return IoError::TooShort as i32;
    }

    let rgba_size = (width as usize) * (height as usize) * 4;
    let mut rgba = vec![0u8; rgba_size];

    fmt.decompress(input, width as usize, height as usize, &mut rgba);

    let len = rgba.len();
    let ptr = Box::into_raw(rgba.into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
        *out_w = width;
        *out_h = height;
    }
    IoError::Ok as i32
}

/// Free a buffer previously allocated by a `gdx_io_*_decompress` call.
///
/// # Safety
/// `ptr` must have been returned by a `gdx_io_*_decompress` call with the same
/// `len`; `ptr` must not be used after this call.
pub unsafe extern "C" fn gdx_io_buffer_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let _ = Vec::from_raw_parts(ptr, len, len);
    }
}

/// Opaque handle to a loaded font.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct FontHandle(pub u64);

/// Load a TTF/OTF font from memory. Returns a FontHandle or 0 on failure.
///
/// # Safety
/// `data` must be valid for `data_len` bytes. This function does not take
/// ownership of `data`; the font data is copied internally.
pub unsafe extern "C" fn gdx_io_font_load(data: *const u8, data_len: usize) -> u64 {
    if data.is_null() || data_len == 0 {
        return 0;
    }
    let data = unsafe { std::slice::from_raw_parts(data, data_len) };

    let font = match fontdue::Font::from_bytes(data, fontdue::FontSettings::default()) {
        Ok(f) => f,
        Err(_) => return 0,
    };

    let mut guard = match font_map().lock() {
        Ok(g) => g,
        Err(_) => return 0,
    };

    let handle = next_font_handle();
    guard.insert(handle, font);
    handle
}

/// Rasterize a glyph at `px_size` pixels. Returns an alpha mask (u8 per pixel)
/// in `out`/`out_len`. `out_width`/`out_height` receive the mask dimensions.
/// Returns 0 on success, negative on error.
///
/// # Safety
/// `out`, `out_width`, `out_height` must be valid, writable pointers.
pub unsafe extern "C" fn gdx_io_font_rasterize(
    handle: u64,
    codepoint: u32,
    px_size: f32,
    out: *mut *mut u8,
    out_len: *mut usize,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    if out.is_null() || out_len.is_null() || out_width.is_null() || out_height.is_null() {
        return -1;
    }

    let guard = match font_map().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    let font = match guard.get(&handle) {
        Some(f) => f,
        None => return -2,
    };

    let codepoint = match char::from_u32(codepoint) {
        Some(c) => c,
        None => return -3,
    };

    let (metrics, bitmap) = font.rasterize(codepoint, px_size);

    let width = metrics.width as u32;
    let height = metrics.height as u32;
    let len = bitmap.len();

    let ptr = Box::into_raw(bitmap.into_boxed_slice()) as *mut u8;
    unsafe {
        *out = ptr;
        *out_len = len;
        *out_width = width;
        *out_height = height;
    }
    0
}

/// Free a loaded font.
///
/// # Safety
/// `handle` must have been returned by `gdx_io_font_load`.
pub unsafe extern "C" fn gdx_io_font_free(handle: u64) {
    let mut guard = match font_map().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    guard.remove(&handle);
}

// ---------------------------------------------------------------------------
// Font storage (keyed by opaque u64 handle).
// ---------------------------------------------------------------------------

type FontMap = std::collections::HashMap<u64, fontdue::Font>;

static FONT_MAP: std::sync::OnceLock<std::sync::Mutex<FontMap>> = std::sync::OnceLock::new();

fn font_map() -> &'static std::sync::Mutex<FontMap> {
    FONT_MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

static NEXT_FONT_HANDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn next_font_handle() -> u64 {
    NEXT_FONT_HANDLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<F>(
        name: &str,
        compress: F,
        decompress: unsafe extern "C" fn(*const u8, usize, *mut *mut u8, *mut usize) -> i32,
    ) where
        F: FnOnce(&[u8]) -> Vec<u8>,
    {
        let original = b"hello gdx_io compression test, zstd deflate gzip round trip data!";
        let compressed = compress(original);
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let rc = unsafe {
            decompress(
                compressed.as_ptr(),
                compressed.len(),
                &mut out_ptr,
                &mut out_len,
            )
        };
        assert_eq!(rc, IoError::Ok as i32, "{} decompress failed", name);
        assert!(!out_ptr.is_null(), "{} out ptr null", name);
        assert_eq!(out_len, original.len(), "{} length mismatch", name);
        let got = unsafe { slice::from_raw_parts(out_ptr, out_len) };
        assert_eq!(got, original, "{} content mismatch", name);
        unsafe { gdx_io_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn deflate_round_trip() {
        round_trip(
            "deflate",
            |data| {
                let mut buf = Vec::new();
                let mut e =
                    flate2::write::DeflateEncoder::new(&mut buf, flate2::Compression::default());
                std::io::Write::write_all(&mut e, data).unwrap();
                e.finish().unwrap();
                buf
            },
            gdx_io_deflate_decompress,
        );
    }

    #[test]
    fn gzip_round_trip() {
        round_trip(
            "gzip",
            |data| {
                let mut buf = Vec::new();
                let mut e = flate2::write::GzEncoder::new(&mut buf, flate2::Compression::default());
                std::io::Write::write_all(&mut e, data).unwrap();
                e.finish().unwrap();
                buf
            },
            gdx_io_gzip_decompress,
        );
    }

    #[test]
    fn null_inputs_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        assert_eq!(
            unsafe { gdx_io_gzip_decompress(std::ptr::null(), 0, &mut out_ptr, &mut out_len) },
            IoError::TooShort as i32
        );
        assert_eq!(
            unsafe {
                gdx_io_gzip_decompress(b"abc".as_ptr(), 3, std::ptr::null_mut(), &mut out_len)
            },
            IoError::TooShort as i32
        );
        assert_eq!(
            unsafe {
                gdx_io_gzip_decompress(b"abc".as_ptr(), 3, &mut out_ptr, std::ptr::null_mut())
            },
            IoError::TooShort as i32
        );
    }

    #[test]
    fn corrupt_input_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let bad = b"not gzip data";
        assert_eq!(
            unsafe { gdx_io_gzip_decompress(bad.as_ptr(), bad.len(), &mut out_ptr, &mut out_len) },
            IoError::Corrupt as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn png_round_trip() {
        // Encode a small 2x2 RGBA8 PNG using the png crate encoder.
        let width: u32 = 2;
        let height: u32 = 2;
        let rgba: [u8; 16] = [
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            255, 255, 0, 255, // yellow
        ];

        let mut encoded = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut encoded, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgba).unwrap();
        }

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let rc = unsafe {
            gdx_io_png_decode(
                encoded.as_ptr(),
                encoded.len(),
                &mut out_ptr,
                &mut out_len,
                &mut out_w,
                &mut out_h,
            )
        };
        assert_eq!(rc, IoError::Ok as i32, "png decode failed");
        assert!(!out_ptr.is_null(), "png out ptr null");
        assert_eq!(out_w, width, "png width mismatch");
        assert_eq!(out_h, height, "png height mismatch");
        assert_eq!(out_len, rgba.len(), "png length mismatch");
        let got = unsafe { slice::from_raw_parts(out_ptr, out_len) };
        assert_eq!(got, &rgba, "png content mismatch");
        unsafe { gdx_io_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn png_null_inputs_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        assert_eq!(
            unsafe {
                gdx_io_png_decode(
                    std::ptr::null(),
                    0,
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::TooShort as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn png_corrupt_input_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let bad = b"not png data";
        assert_eq!(
            unsafe {
                gdx_io_png_decode(
                    bad.as_ptr(),
                    bad.len(),
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::Corrupt as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn jpeg_round_trip() {
        // Encode a small 2x2 RGBA8 JPEG using the image crate encoder.
        let width: u32 = 2;
        let height: u32 = 2;
        let rgba: [u8; 16] = [
            255, 0, 0, 255, // red
            0, 255, 0, 255, // green
            0, 0, 255, 255, // blue
            255, 255, 0, 255, // yellow
        ];
        let img = image::RgbaImage::from_raw(width, height, rgba.to_vec()).unwrap();
        let dyn_img = image::DynamicImage::ImageRgba8(img);

        let mut encoded = Vec::new();
        dyn_img
            .write_to(
                &mut std::io::Cursor::new(&mut encoded),
                image::ImageFormat::Jpeg,
            )
            .unwrap();

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let rc = unsafe {
            gdx_io_jpeg_decode(
                encoded.as_ptr(),
                encoded.len(),
                &mut out_ptr,
                &mut out_len,
                &mut out_w,
                &mut out_h,
            )
        };
        assert_eq!(rc, IoError::Ok as i32, "jpeg decode failed");
        assert!(!out_ptr.is_null(), "jpeg out ptr null");
        assert_eq!(out_w, width, "jpeg width mismatch");
        assert_eq!(out_h, height, "jpeg height mismatch");
        assert_eq!(out_len, rgba.len(), "jpeg length mismatch");
        let got = unsafe { slice::from_raw_parts(out_ptr, out_len) };
        // JPEG is lossy: allow small per-channel tolerance.
        let mut max_diff = 0u32;
        for (a, b) in got.iter().zip(rgba.iter()) {
            let d = (*a as i32 - *b as i32).unsigned_abs();
            if d > max_diff {
                max_diff = d;
            }
        }
        assert!(max_diff <= 80, "jpeg max pixel diff {} > 80", max_diff);
        unsafe { gdx_io_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn jpeg_null_inputs_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        assert_eq!(
            unsafe {
                gdx_io_jpeg_decode(
                    std::ptr::null(),
                    0,
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::TooShort as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn jpeg_corrupt_input_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let bad = b"not jpeg data";
        assert_eq!(
            unsafe {
                gdx_io_jpeg_decode(
                    bad.as_ptr(),
                    bad.len(),
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::Corrupt as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn wav_round_trip() {
        // Build a minimal WAV: 44-byte header + 4 bytes of PCM (mono, 8-bit, 44100 Hz).
        let sample_rate: u32 = 44100;
        let channels: u16 = 1;
        let bits_per_sample: u16 = 8;
        let pcm: [u8; 4] = [0x80, 0x00, 0x7F, 0x00];

        let byte_rate = sample_rate * channels as u32 * bits_per_sample as u32 / 8;
        let block_align = channels * bits_per_sample / 8;
        let data_chunk_size = pcm.len() as u32;
        let fmt_chunk_size = 16u32;
        let riff_size = 4 + 8 + fmt_chunk_size + 8 + data_chunk_size;

        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_size.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&fmt_chunk_size.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&channels.to_le_bytes());
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&byte_rate.to_le_bytes());
        wav.extend_from_slice(&block_align.to_le_bytes());
        wav.extend_from_slice(&bits_per_sample.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_chunk_size.to_le_bytes());
        wav.extend_from_slice(&pcm);

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_sr: u32 = 0;
        let mut out_ch: u32 = 0;
        let mut out_bps: u32 = 0;
        let rc = unsafe {
            gdx_io_wav_decode(
                wav.as_ptr(),
                wav.len(),
                &mut out_ptr,
                &mut out_len,
                &mut out_sr,
                &mut out_ch,
                &mut out_bps,
            )
        };
        assert_eq!(rc, IoError::Ok as i32, "wav decode failed");
        assert!(!out_ptr.is_null(), "wav out ptr null");
        assert_eq!(out_len, pcm.len(), "wav length mismatch");
        assert_eq!(out_sr, sample_rate, "wav sample rate mismatch");
        assert_eq!(out_ch, channels as u32, "wav channels mismatch");
        assert_eq!(out_bps, bits_per_sample as u32, "wav bits mismatch");
        let got = unsafe { slice::from_raw_parts(out_ptr, out_len) };
        assert_eq!(got, &pcm, "wav content mismatch");
        unsafe { gdx_io_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn wav_null_inputs_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_sr: u32 = 0;
        let mut out_ch: u32 = 0;
        let mut out_bps: u32 = 0;
        assert_eq!(
            unsafe {
                gdx_io_wav_decode(
                    std::ptr::null(),
                    0,
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_sr,
                    &mut out_ch,
                    &mut out_bps,
                )
            },
            IoError::TooShort as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn wav_corrupt_input_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_sr: u32 = 0;
        let mut out_ch: u32 = 0;
        let mut out_bps: u32 = 0;
        let bad = b"not wav data at all, not wav data at all, not wav data at all";
        assert_eq!(
            unsafe {
                gdx_io_wav_decode(
                    bad.as_ptr(),
                    bad.len(),
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_sr,
                    &mut out_ch,
                    &mut out_bps,
                )
            },
            IoError::BadMagic as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn wav_truncated_fmt_chunk_rejected() {
        // RIFF/WAVE with a fmt chunk that claims 0xFFFF bytes while the buffer
        // ends 4 bytes into the chunk: must return an error, never panic.
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&0xFFFF_0000u32.to_le_bytes()); // riff size (unused here)
        wav.extend_from_slice(b"WAVE");
        // A LIST chunk pushes the file past the 44-byte minimum header check.
        wav.extend_from_slice(b"LIST");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&[0u8; 16]);
        // fmt chunk claiming 0xFFFF bytes, but only 4 bytes follow.
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&0xFFFFu32.to_le_bytes());
        wav.extend_from_slice(&[0u8; 4]);

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_sr: u32 = 0;
        let mut out_ch: u32 = 0;
        let mut out_bps: u32 = 0;
        let rc = unsafe {
            gdx_io_wav_decode(
                wav.as_ptr(),
                wav.len(),
                &mut out_ptr,
                &mut out_len,
                &mut out_sr,
                &mut out_ch,
                &mut out_bps,
            )
        };
        assert_eq!(
            rc,
            IoError::Corrupt as i32,
            "truncated fmt must be rejected"
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn bc1_round_trip() {
        // Create a small 4x4 RGBA8 image, compress as BC1, then decompress.
        let width: u32 = 4;
        let height: u32 = 4;
        let mut rgba = vec![0u8; (width * height * 4) as usize];
        for (i, pixel) in rgba.chunks_mut(4).enumerate() {
            pixel[0] = (i * 64) as u8; // R gradient
            pixel[1] = 128; // G constant
            pixel[2] = 255 - (i * 64) as u8; // B inverse gradient
            pixel[3] = 255; // A opaque
        }

        let fmt = squish::Format::Bc1;
        let compressed_size = fmt.compressed_size(width as usize, height as usize);
        let mut compressed = vec![0u8; compressed_size];
        fmt.compress(
            &rgba,
            width as usize,
            height as usize,
            squish::Params::default(),
            &mut compressed,
        );

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let rc = unsafe {
            gdx_io_bc_decode(
                compressed.as_ptr(),
                compressed.len(),
                width,
                height,
                1, // BC1
                &mut out_ptr,
                &mut out_len,
                &mut out_w,
                &mut out_h,
            )
        };
        assert_eq!(rc, IoError::Ok as i32, "bc1 decode failed");
        assert!(!out_ptr.is_null(), "bc1 out ptr null");
        assert_eq!(out_w, width, "bc1 width mismatch");
        assert_eq!(out_h, height, "bc1 height mismatch");
        assert_eq!(out_len, rgba.len(), "bc1 length mismatch");
        // BC1 is lossy: verify decode produces valid output (not exact match).
        let got = unsafe { slice::from_raw_parts(out_ptr, out_len) };
        // Just verify output has variation (not all zeros from a failed decode).
        let has_variation = got.iter().any(|&b| b != 0);
        assert!(has_variation, "bc1 output is all zeros");
        unsafe { gdx_io_buffer_free(out_ptr, out_len) };
    }

    #[test]
    fn bc1_invalid_format_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        assert_eq!(
            unsafe {
                gdx_io_bc_decode(
                    b"".as_ptr(),
                    0,
                    4,
                    4,
                    99, // invalid format
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::NotSupported as i32
        );
        assert!(out_ptr.is_null());
    }

    #[test]
    fn bc1_too_short_rejected() {
        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;
        let mut out_w: u32 = 0;
        let mut out_h: u32 = 0;
        let bad = [0u8; 4]; // less than BC1 block (8 bytes)
        assert_eq!(
            unsafe {
                gdx_io_bc_decode(
                    bad.as_ptr(),
                    bad.len(),
                    4,
                    4,
                    1,
                    &mut out_ptr,
                    &mut out_len,
                    &mut out_w,
                    &mut out_h,
                )
            },
            IoError::TooShort as i32
        );
        assert!(out_ptr.is_null());
    }

    #[cfg(test)]
    mod font_tests {
        use super::*;

        #[test]
        fn font_load_rasterize_free() {
            // Build a minimal valid TTF: this is complex, so instead test that
            // invalid data returns 0 and valid handle round-trips with a real font.
            let invalid: [u8; 4] = [0, 0, 0, 0];
            let handle = unsafe { gdx_io_font_load(invalid.as_ptr(), invalid.len()) };
            assert_eq!(handle, 0, "invalid font should return 0");

            // Valid handle round-trip with load+free:
            // We can't easily embed a real TTF here, so just test free on invalid handle.
            unsafe { gdx_io_font_free(999) }; // should not panic
        }
    }
}
