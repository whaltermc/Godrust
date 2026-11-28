//! Audio mixer and resampling. Phase 5.
//! All FFI functions use opaque handles and POD buffers only.
//! No Godot types cross the boundary.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use std::sync::atomic::{AtomicU64, Ordering};

/// Error codes for the audio layer.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum AudioError {
    Ok = 0,
    NotFound = -1,
    InvalidHandle = -2,
    OutOfMemory = -3,
    InvalidFormat = -4,
}

/// Opaque handle to an audio buffer (PCM data).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct AudioBufferHandle(pub u64);

/// Opaque handle to an audio channel (mixer channel).
#[repr(transparent)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct AudioChannelHandle(pub u64);

/// Audio format description.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u32,
    pub bits_per_sample: u32,
}

/// PCM audio buffer (interleaved samples, float32).
#[repr(C)]
#[derive(Debug, Clone)]
pub struct AudioBuffer {
    pub sample_rate: u32,
    pub channels: u32,
    pub sample_count: u32,
    // samples are stored separately; this struct is just metadata
}

/// Audio channel state (POD).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct AudioChannelState {
    pub volume: f32,  // 0.0 to 1.0+
    pub pan: f32,     // -1.0 (left) to 1.0 (right)
    pub pitch: f32,   // 1.0 = normal speed
    pub looping: u32, // 0 = no, 1 = yes
    pub playing: u32, // 0 = stopped, 1 = playing
}

/// Audio buffer storage: samples + format metadata.
#[derive(Debug, Clone)]
struct AudioBufferData {
    samples: Vec<f32>,
    sample_rate: u32,
    channels: u32,
}

/// Audio buffer storage (keyed by opaque u64 handle).
type AudioBufferMap = HashMap<u64, AudioBufferData>;

static AUDIO_BUFFERS: OnceLock<Mutex<AudioBufferMap>> = OnceLock::new();

fn audio_buffers() -> &'static Mutex<HashMap<u64, AudioBufferData>> {
    AUDIO_BUFFERS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_BUFFER_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_buffer_handle() -> u64 {
    NEXT_BUFFER_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Audio channel storage.
type AudioChannelMap = HashMap<u64, AudioChannel>;

static AUDIO_CHANNELS: OnceLock<Mutex<AudioChannelMap>> = OnceLock::new();

fn audio_channels() -> &'static Mutex<HashMap<u64, AudioChannel>> {
    AUDIO_CHANNELS.get_or_init(|| Mutex::new(HashMap::new()))
}

static NEXT_CHANNEL_HANDLE: AtomicU64 = AtomicU64::new(1);

fn next_channel_handle() -> u64 {
    NEXT_CHANNEL_HANDLE.fetch_add(1, Ordering::Relaxed)
}

/// Audio channel state.
#[derive(Debug, Clone)]
struct AudioChannel {
    buffer_handle: Option<u64>,
    position: f32, // sample position (float for sub-sample accuracy)
    volume: f32,
    pan: f32,
    pitch: f32,
    looping: bool,
    playing: bool,
}

/// Create an audio buffer with the given sample data (interleaved float32).
///
/// `data` must be valid for `sample_count * channels` floats.
/// Returns a buffer handle or 0 on failure.
///
/// # Safety
/// `data` must be valid for `sample_count * channels` floats.
pub unsafe extern "C" fn gfx_audio_buffer_create(
    sample_rate: u32,
    channels: u32,
    data: *const f32,
    sample_count: u32,
) -> u64 {
    if data.is_null() || sample_count == 0 || channels == 0 || sample_rate == 0 {
        return 0;
    }
    let data =
        unsafe { std::slice::from_raw_parts(data, sample_count as usize * channels as usize) };
    let samples: Vec<f32> = data.to_vec();

    let handle = next_buffer_handle();
    audio_buffers().lock().unwrap().insert(
        handle,
        AudioBufferData {
            samples,
            sample_rate,
            channels,
        },
    );
    handle
}

/// Destroy an audio buffer.
///
/// # Safety
/// `handle` must have been returned by `gfx_audio_buffer_create`.
pub unsafe extern "C" fn gfx_audio_buffer_destroy(handle: u64) {
    audio_buffers().lock().unwrap().remove(&handle);
}

/// Get buffer info: sample_rate, channels, sample_count.
///
/// # Safety
/// `handle` must be valid. `out_sample_rate`, `out_channels`, `out_sample_count`
/// must be valid writable pointers.
pub unsafe extern "C" fn gfx_audio_buffer_info(
    handle: u64,
    out_sample_rate: *mut u32,
    out_channels: *mut u32,
    out_sample_count: *mut u32,
) -> i32 {
    if out_sample_rate.is_null() || out_channels.is_null() || out_sample_count.is_null() {
        return AudioError::InvalidHandle as i32;
    }
    let buffers = match audio_buffers().lock() {
        Ok(b) => b,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match buffers.get(&handle) {
        Some(buf) => {
            unsafe {
                *out_sample_rate = buf.sample_rate;
                *out_channels = buf.channels;
                *out_sample_count = buf.samples.len() as u32 / buf.channels;
            }
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Create an audio channel.
///
/// Returns a channel handle or 0 on failure.
///
/// # Safety
/// Caller must eventually call `gfx_audio_channel_destroy`.
pub unsafe extern "C" fn gfx_audio_channel_create() -> u64 {
    let handle = next_channel_handle();
    audio_channels().lock().unwrap().insert(
        handle,
        AudioChannel {
            buffer_handle: None,
            position: 0.0,
            volume: 1.0,
            pan: 0.0,
            pitch: 1.0,
            looping: false,
            playing: false,
        },
    );
    handle
}

/// Destroy an audio channel.
///
/// # Safety
/// `handle` must have been returned by `gfx_audio_channel_create`.
pub unsafe extern "C" fn gfx_audio_channel_destroy(handle: u64) {
    audio_channels().lock().unwrap().remove(&handle);
}

/// Bind a buffer to a channel.
///
/// # Safety
/// `channel_handle` and `buffer_handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_bind(channel_handle: u64, buffer_handle: u64) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&channel_handle) {
        Some(channel) => {
            channel.buffer_handle = Some(buffer_handle);
            channel.position = 0.0;
            channel.playing = true;
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Set channel volume (0.0 to 1.0+).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_set_volume(handle: u64, volume: f32) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&handle) {
        Some(channel) => {
            channel.volume = volume;
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Set channel pan (-1.0 left to 1.0 right).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_set_pan(handle: u64, pan: f32) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&handle) {
        Some(channel) => {
            channel.pan = pan.clamp(-1.0, 1.0);
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Set channel pitch (1.0 = normal speed).
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_set_pitch(handle: u64, pitch: f32) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&handle) {
        Some(channel) => {
            channel.pitch = pitch.max(0.01);
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Set channel looping.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_set_looping(handle: u64, looping: u32) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&handle) {
        Some(channel) => {
            channel.looping = looping != 0;
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Set channel playing state.
///
/// # Safety
/// `handle` must be valid.
pub unsafe extern "C" fn gfx_audio_channel_set_playing(handle: u64, playing: u32) -> i32 {
    let mut channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get_mut(&handle) {
        Some(channel) => {
            channel.playing = playing != 0;
            if playing != 0 {
                channel.position = 0.0;
            }
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Get channel state.
///
/// # Safety
/// `handle` must be valid. `out_state` must be a valid writable pointer.
pub unsafe extern "C" fn gfx_audio_channel_get_state(
    handle: u64,
    out_state: *mut AudioChannelState,
) -> i32 {
    if out_state.is_null() {
        return AudioError::InvalidHandle as i32;
    }
    let channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };
    match channels.get(&handle) {
        Some(channel) => {
            unsafe {
                *out_state = AudioChannelState {
                    volume: channel.volume,
                    pan: channel.pan,
                    pitch: channel.pitch,
                    looping: channel.looping as u32,
                    playing: channel.playing as u32,
                };
            }
            AudioError::Ok as i32
        }
        None => AudioError::InvalidHandle as i32,
    }
}

/// Mix audio from all playing channels into `out_buffer` (interleaved float32 stereo).
/// `out_buffer` must hold `frame_count * 2` floats (stereo output).
/// Returns the number of frames written.
///
/// # Safety
/// `out_buffer` must be valid for `frame_count * 2` floats.
pub unsafe extern "C" fn gfx_audio_channel_mix(out_buffer: *mut f32, frame_count: u32) -> i32 {
    if out_buffer.is_null() || frame_count == 0 {
        return AudioError::InvalidHandle as i32;
    }
    let out_buffer =
        unsafe { std::slice::from_raw_parts_mut(out_buffer, frame_count as usize * 2) };

    // Clear output buffer
    for sample in out_buffer.iter_mut() {
        *sample = 0.0;
    }

    let channels = match audio_channels().lock() {
        Ok(c) => c,
        Err(_) => return AudioError::InvalidHandle as i32,
    };

    // Collect active channels
    let active_channels: Vec<AudioChannel> = channels
        .iter()
        .filter(|(_, c)| c.playing && c.buffer_handle.is_some())
        .map(|(_, c)| c.clone())
        .collect();
    drop(channels);

    // Mix each active channel into the output
    for channel in &active_channels {
        let buffer_handle = match channel.buffer_handle {
            Some(h) => h,
            None => continue,
        };
        let buffers = match audio_buffers().lock() {
            Ok(b) => b,
            Err(_) => return AudioError::InvalidHandle as i32,
        };
        let buf = match buffers.get(&buffer_handle) {
            Some(b) => b,
            None => continue,
        };

        let samples = &buf.samples;
        let mut pos = channel.position;
        let pitch = channel.pitch;
        let volume = channel.volume;
        let pan = channel.pan;
        let looping = channel.looping;

        let left_gain = volume * (1.0 - pan) * 0.5;
        let right_gain = volume * (1.0 + pan) * 0.5;

        let sample_count = samples.len();
        let mut frame_idx = 0;

        while frame_idx < frame_count as usize {
            let idx = pos as usize;
            if idx >= sample_count {
                if looping {
                    pos = 0.0;
                    continue;
                } else {
                    break;
                }
            }

            let sample = samples[idx];
            out_buffer[frame_idx * 2] += sample * left_gain;
            out_buffer[frame_idx * 2 + 1] += sample * right_gain;

            pos += pitch;
            frame_idx += 1;
        }
        drop(buffers);
    }

    frame_count as i32
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    #[test]
    fn audio_buffer_create_destroy() {
        let data: [f32; 4] = [0.1, 0.2, 0.3, 0.4];
        let h = unsafe { gfx_audio_buffer_create(44100, 1, data.as_ptr(), data.len() as u32) };
        assert_ne!(h, 0);
        unsafe {
            gfx_audio_buffer_destroy(h);
        }
    }

    #[test]
    fn audio_buffer_null_data_rejected() {
        assert_eq!(
            unsafe { gfx_audio_buffer_create(44100, 1, std::ptr::null(), 10) },
            0
        );
    }

    #[test]
    fn audio_buffer_info() {
        let data: [f32; 8] = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let h = unsafe { gfx_audio_buffer_create(44100, 2, data.as_ptr(), 4) };
        assert_ne!(h, 0);

        let mut sr = 0;
        let mut ch = 0;
        let mut sc = 0;
        assert_eq!(
            unsafe { gfx_audio_buffer_info(h, &mut sr, &mut ch, &mut sc) },
            AudioError::Ok as i32
        );
        assert_eq!(sr, 44100);
        assert_eq!(ch, 2);
        assert_eq!(sc, 4);

        unsafe {
            gfx_audio_buffer_destroy(h);
        }
    }

    #[test]
    fn audio_channel_create_bind_play() {
        let buf_handle = unsafe {
            let data: [f32; 4] = [0.5, -0.5, 0.25, -0.25];
            gfx_audio_buffer_create(44100, 1, data.as_ptr(), data.len() as u32)
        };
        assert_ne!(buf_handle, 0);

        let ch_handle = unsafe { gfx_audio_channel_create() };
        assert_ne!(ch_handle, 0);

        assert_eq!(
            unsafe { gfx_audio_channel_bind(ch_handle, buf_handle) },
            AudioError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_audio_channel_set_volume(ch_handle, 0.5) },
            AudioError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_audio_channel_set_pan(ch_handle, 0.0) },
            AudioError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_audio_channel_set_pitch(ch_handle, 1.0) },
            AudioError::Ok as i32
        );
        assert_eq!(
            unsafe { gfx_audio_channel_set_playing(ch_handle, 1) },
            AudioError::Ok as i32
        );

        // Mix should produce output
        let mut out = [0.0f32; 8]; // 4 frames stereo
        let frames = unsafe { gfx_audio_channel_mix(out.as_mut_ptr(), 4) };
        assert_eq!(frames, 4);
        // First sample should be 0.5 * 0.5 (volume) * 0.5 (pan gain) = 0.125
        assert!((out[0] - 0.125).abs() < 0.001);

        unsafe {
            gfx_audio_channel_destroy(ch_handle);
            gfx_audio_buffer_destroy(buf_handle);
        }
    }

    #[test]
    fn audio_channel_invalid_handle() {
        assert_eq!(
            unsafe { gfx_audio_channel_set_volume(99999, 0.5) },
            AudioError::InvalidHandle as i32
        );
        assert_eq!(
            unsafe { gfx_audio_channel_bind(99999, 0) },
            AudioError::InvalidHandle as i32
        );

        let mut state = AudioChannelState {
            volume: 0.0,
            pan: 0.0,
            pitch: 0.0,
            looping: 0,
            playing: 0,
        };
        assert_eq!(
            unsafe { gfx_audio_channel_get_state(99999, &mut state) },
            AudioError::InvalidHandle as i32
        );
    }

    #[test]
    fn audio_mix_silence() {
        let mut out = [0.0f32; 8];
        let frames = unsafe { gfx_audio_channel_mix(out.as_mut_ptr(), 4) };
        assert_eq!(frames, 4);
        for s in &out {
            assert!((*s - 0.0).abs() < 0.001, "expected silence, got {}", s);
        }
    }
}
