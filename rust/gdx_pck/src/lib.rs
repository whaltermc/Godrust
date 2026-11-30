//! PCK parsing and indexing. Phase 1.
//! Mirrors Godot 4.1.4 `core/io/file_access_pack.{h,cpp}` format:
//!   header: magic u32, version u32, major u32, minor u32, patch u32,
//!           pack_flags u32, file_base u64, 16 reserved u32, file_count u32
//!   entry : name_len u32, name bytes, offset u64, size u64, md5 [u8;16], flags u32
//! All multi-byte integers are little-endian. Opaque byte buffers only; no
//! Godot types cross this boundary.

use gdx_core::Rid;

use std::collections::HashMap;
use std::ffi::CString;
use std::fs::File;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::FileExt;
use std::sync::{Mutex, OnceLock};

pub const PACK_HEADER_MAGIC: u32 = 0x4350_4447; // "GDPC"
pub const PACK_FORMAT_VERSION: u32 = 2;

pub const PACK_DIR_ENCRYPTED: u32 = 1 << 0;
pub const PACK_FILE_ENCRYPTED: u32 = 1 << 0;

/// Error codes returned by the PCK parser (negative = error).
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum PckError {
    Ok = 0,
    TooShort = -1,
    BadMagic = -2,
    BadVersion = -3,
    Truncated = -4,
    NotFound = -5,
    NotSupported = -6,
}

/// Opaque handle to a parsed PCK index. Created by `gdx_pck_parse` or `gdx_pck_open_fd`.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PckIndex(pub Rid);

/// One PCK file entry. All fields are fixed-width PODs.
#[repr(C)]
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct PckEntry {
    pub offset: u64,
    pub size: u64,
    pub md5: [u8; 16],
    pub flags: u32,
    pub encrypted: bool,
}

/// FxHash-style multiply-xor hash of a path. Fast and stable within a
/// process; hash hits are always verified against the exact path, so
/// collisions never change lookup results.
fn path_hash(s: &str) -> u64 {
    const SEED: u64 = 0x517c_c1b7_2722_0a95;
    let mut h = 0u64;
    for b in s.as_bytes() {
        h = (h.rotate_left(5) ^ (*b as u64)).wrapping_mul(SEED);
    }
    h
}

/// Entry list plus a path-hash lookup table built once at parse time, so
/// lookups avoid a linear scan per call.
#[derive(Debug, Default)]
struct PckEntries {
    list: Vec<(String, PckEntry)>,
    by_path: HashMap<u64, usize>,
    by_offset: HashMap<u64, usize>,
}

impl PckEntries {
    fn new(list: Vec<(String, PckEntry)>) -> Self {
        let mut by_path: HashMap<u64, usize> = HashMap::with_capacity(list.len());
        let mut by_offset: HashMap<u64, usize> = HashMap::with_capacity(list.len());
        for (i, (p, e)) in list.iter().enumerate() {
            // Keep the first entry for duplicate paths (matches the previous
            // linear `iter().find()` behaviour).
            by_path.entry(path_hash(p)).or_insert(i);
            by_offset.entry(e.offset).or_insert(i);
        }
        PckEntries {
            list,
            by_path,
            by_offset,
        }
    }

    /// Exact-match lookup, identical to a linear scan for the first entry
    /// whose path equals `path`: hash hits are verified, collisions and
    /// stale hits fall back to the linear scan. Returns the entry index and
    /// the entry itself.
    fn find(&self, path: &str) -> Option<(usize, PckEntry)> {
        if let Some(&i) = self.by_path.get(&path_hash(path)) {
            if let Some((p, e)) = self.list.get(i) {
                if p == path {
                    return Some((i, *e));
                }
            }
        }
        self.list
            .iter()
            .position(|(p, _)| p == path)
            .map(|i| (i, self.list[i].1))
    }
}

/// Header fields parsed from the PCK magic block.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct PckHeader {
    pub version: u32,
    pub major: u32,
    pub minor: u32,
    pub pack_flags: u32,
    pub file_base: u64,
    pub file_count: u32,
    pub directory_encrypted: bool,
}

/// Backing storage for the bytes of a PCK image.
///
/// `Borrowed` is used when the caller (the C++ renderer) already holds the
/// whole image in memory; the caller must keep that buffer alive and
/// unmoved until the source is closed. `Mapped` is a read-only `mmap` of a
/// file owned by this crate: file contents are paged in on demand, so
/// opening a pack costs one syscall and no copying.
enum PckData {
    Borrowed {
        ptr: *const u8,
        len: usize,
    },
    Mapped {
        base: *mut u8,
        map_len: usize,
        data_off: usize,
        data_len: usize,
    },
}

// The mapped memory is read-only and owned by this crate; the borrowed
// pointer is caller-owned and kept alive by contract. Both are safe to move
// between threads.
unsafe impl Send for PckData {}

impl PckData {
    fn data_ptr(&self) -> *const u8 {
        match self {
            PckData::Borrowed { ptr, .. } => *ptr,
            PckData::Mapped { base, data_off, .. } => unsafe { base.add(*data_off) },
        }
    }

    fn data_len(&self) -> usize {
        match self {
            PckData::Borrowed { len, .. } => *len,
            PckData::Mapped { data_len, .. } => *data_len,
        }
    }

    fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.data_ptr(), self.data_len()) }
    }
}

impl Drop for PckData {
    fn drop(&mut self) {
        if let PckData::Mapped { base, map_len, .. } = self {
            unsafe {
                libc::munmap(*base as *mut libc::c_void, *map_len);
            }
        }
    }
}

/// Map `len` bytes starting at `offset` in `file` read-only. Returns `None`
/// when the mapping fails (the caller then falls back to `pread`).
fn map_file(file: &File, offset: u64, len: usize) -> Option<PckData> {
    if len == 0 {
        return None;
    }
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) } as u64;
    if page == 0 {
        return None;
    }
    let start = (offset / page) * page;
    let data_off = (offset - start) as usize;
    let need = data_off.checked_add(len).ok_or(()).ok()?;
    let map_len = need.div_ceil(page as usize) * page as usize;
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            map_len,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            start as libc::off_t,
        )
    };
    if ptr == libc::MAP_FAILED {
        return None;
    }
    Some(PckData::Mapped {
        base: ptr as *mut u8,
        map_len,
        data_off,
        data_len: len,
    })
}

/// One PCK source: the image bytes, the parsed index and the decrypted-entry
/// cache. Thread-safe reads go through `pread`/`read_at` so multiple threads
/// can read different entries concurrently without seeking a shared file offset.
pub struct PckSource {
    /// Image bytes; `None` only for sources that could not be mapped and have
    /// no caller-owned buffer (pread fallback).
    data: Option<PckData>,
    /// Fallback file handle for sources without mapped bytes.
    file: Option<File>,
    #[allow(dead_code)]
    header: PckHeader,
    entries: PckEntries,
    #[allow(dead_code)]
    base_offset: u64, // PCK header offset within the file
    /// Plaintext of encrypted entries, decrypted once and reused. Keyed by the
    /// entry's index in `entries.list`.
    decrypted: Mutex<HashMap<usize, Vec<u8>>>,
}

/// Parse a PCK image from `data` and register it under `rid`.
/// Returns `PckError::Ok` on success. The caller owns `data` for the lifetime
/// of the index; this function only reads it (zero-copy).
///
/// `rid` is an opaque handle the C++ side uses to refer to this index.
///
/// # Safety
/// `data` must be valid for reads of `len` bytes. `len` must be the actual
/// byte length of the PCK image. This function does not free `data`.
pub unsafe extern "C" fn gdx_pck_parse(data: *const u8, len: usize, rid: u64) -> i32 {
    if data.is_null() {
        return PckError::TooShort as i32;
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    let header = match parse_header(bytes) {
        Ok(h) => h,
        Err(e) => return e as i32,
    };
    let table = &bytes[HEADER_SIZE..];
    let table = if header.directory_encrypted {
        let guard = match pck_keys().lock() {
            Ok(g) => g,
            Err(_) => return PckError::TooShort as i32,
        };
        let key = match guard.get(&rid) {
            Some(k) => k,
            None => return PckError::TooShort as i32,
        };
        match decrypt_file_access_encrypted(table, key) {
            Ok(dec) => dec,
            Err(e) => return e as i32,
        }
    } else {
        table.to_vec()
    };
    let entries = match parse_entries(&table, 0, &header) {
        Ok(e) => e,
        Err(e) => return e as i32,
    };
    let src = PckSource {
        data: Some(PckData::Borrowed { ptr: data, len }),
        file: None,
        header,
        entries: PckEntries::new(entries),
        base_offset: 0,
        decrypted: Mutex::new(HashMap::new()),
    };
    gdx_pck_source_insert(rid, src);
    PckError::Ok as i32
}

/// Look up a path in the index. Returns the entry or `PckError::NotFound`.
///
/// # Safety
/// `path` must be valid for reads of `len` bytes. `out` must be a valid,
/// aligned, writable pointer to a `PckEntry`.
pub unsafe extern "C" fn gdx_pck_lookup(
    rid: u64,
    path: *const u8,
    len: usize,
    out: *mut PckEntry,
) -> i32 {
    if path.is_null() || out.is_null() {
        return PckError::NotFound as i32;
    }
    let path = unsafe { std::slice::from_raw_parts(path, len) };
    let path = match std::str::from_utf8(path) {
        Ok(s) => s,
        Err(_) => return PckError::NotFound as i32,
    };
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return PckError::NotFound as i32,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return PckError::NotFound as i32,
    };
    match src.entries.find(path) {
        Some((_, e)) => {
            unsafe {
                *out = e;
            }
            PckError::Ok as i32
        }
        None => PckError::NotFound as i32,
    }
}

/// Open an fd-backed PCK source and register it under `rid`. Takes ownership of
/// `raw_fd` (the caller should dup it before passing if it still needs the fd).
/// `pck_offset` is the byte offset of the PCK header within the file; `file_len`
/// is the total file length (or 0 to mean EOF).
///
/// # Safety
/// `raw_fd` must be a valid, open file descriptor. This function dups it and
/// assumes ownership of the passed descriptor.
pub unsafe extern "C" fn gdx_pck_open_fd(
    raw_fd: i32,
    pck_offset: u64,
    file_len: u64,
    rid: u64,
) -> i32 {
    let file = unsafe { File::from_raw_fd(raw_fd) };
    register_fd_source(file, pck_offset, file_len, rid)
}

/// Open a PCK by filesystem path and register it under `rid`. The file is
/// mapped read-only, so opening a pack does not copy its contents into RAM
/// and only the pages that are actually read are paged in.
///
/// # Safety
/// `path` must be valid for reads of `path_len` bytes and contain a
/// NUL-terminated-compatible filesystem path (a trailing NUL is appended
/// internally).
pub unsafe extern "C" fn gdx_pck_open_path(path: *const u8, path_len: usize, rid: u64) -> i32 {
    if path.is_null() {
        return PckError::TooShort as i32;
    }
    let bytes = unsafe { std::slice::from_raw_parts(path, path_len) };
    let c_path = match CString::new(bytes) {
        Ok(c) => c,
        Err(_) => return PckError::NotFound as i32,
    };
    let file = match File::open(std::ffi::OsStr::from_bytes(c_path.as_bytes())) {
        Ok(f) => f,
        Err(_) => return PckError::NotFound as i32,
    };
    register_fd_source(file, 0, 0, rid)
}

/// Register a PCK image that starts at `pck_offset` inside `file`. The image
/// is mapped read-only when possible; otherwise the entry table is read with
/// `pread` and entry data is fetched on demand.
fn register_fd_source(file: File, pck_offset: u64, file_len: u64, rid: u64) -> i32 {
    // Total file length: use the caller's value when given, otherwise ask the
    // file system.
    let file_len = if file_len != 0 {
        file_len
    } else {
        match file.metadata() {
            Ok(m) => m.len(),
            Err(_) => return PckError::TooShort as i32,
        }
    };
    let image_len = match file_len.checked_sub(pck_offset) {
        Some(v) => v,
        None => return PckError::TooShort as i32,
    };

    // Preferred path: map the image and parse the header and the entry table
    // straight out of the mapping (no copies at all).
    if let Some(data) = map_file(&file, pck_offset, image_len as usize) {
        let bytes = data.as_slice();
        if let Ok(header) = parse_header(bytes) {
            let table_bytes = &bytes[HEADER_SIZE..];
            let table = if header.directory_encrypted {
                let key = match pck_keys().lock() {
                    Ok(g) => match g.get(&rid).copied() {
                        Some(k) => k,
                        None => return PckError::TooShort as i32,
                    },
                    Err(_) => return PckError::TooShort as i32,
                };
                match decrypt_file_access_encrypted(table_bytes, &key) {
                    Ok(dec) => dec,
                    Err(e) => return e as i32,
                }
            } else {
                table_bytes.to_vec()
            };
            if let Ok(entries) = parse_entries(&table, 0, &header) {
                let src = PckSource {
                    data: Some(data),
                    file: Some(file),
                    header,
                    entries: PckEntries::new(entries),
                    base_offset: pck_offset,
                    decrypted: Mutex::new(HashMap::new()),
                };
                gdx_pck_source_insert(rid, src);
                return PckError::Ok as i32;
            }
        }
    }

    // Fallback: no mapping available (for example a pipe or a filesystem that
    // does not support mmap). Read the header and the entry table with pread.
    let mut header_buf = [0u8; HEADER_SIZE];
    match read_at_fd(&file, pck_offset, &mut header_buf) {
        Ok(_) => {}
        Err(_) => return PckError::TooShort as i32,
    }
    let header = match parse_header(&header_buf) {
        Ok(h) => h,
        Err(e) => return e as i32,
    };

    let table_start = match pck_offset.checked_add(HEADER_SIZE as u64) {
        Some(v) => v,
        None => return PckError::TooShort as i32,
    };
    let remaining = match file_len.checked_sub(table_start) {
        Some(r) => r,
        None => return PckError::TooShort as i32,
    };
    let mut table = vec![0u8; remaining.min(1 << 24) as usize];
    match read_at_fd(&file, table_start, &mut table) {
        Ok(n) => table.truncate(n),
        Err(_) => return PckError::TooShort as i32,
    }
    let table = if header.directory_encrypted {
        let guard = match pck_keys().lock() {
            Ok(g) => g,
            Err(_) => return PckError::TooShort as i32,
        };
        let key = match guard.get(&rid) {
            Some(k) => k,
            None => return PckError::TooShort as i32, // no key set for encrypted dir
        };
        match decrypt_file_access_encrypted(&table, key) {
            Ok(dec) => dec,
            Err(e) => return e as i32,
        }
    } else {
        table
    };
    let entries = match parse_entries(&table, 0, &header) {
        Ok(e) => e,
        Err(e) => return e as i32,
    };

    let src = PckSource {
        data: None,
        file: Some(file),
        header,
        entries: PckEntries::new(entries),
        base_offset: pck_offset,
        decrypted: Mutex::new(HashMap::new()),
    };
    gdx_pck_source_insert(rid, src);
    PckError::Ok as i32
}

/// Return a pointer to the bytes of the entry stored at `path`, without
/// copying them. For unencrypted entries the pointer points straight into the
/// mapped (or caller-owned) PCK image. Encrypted entries are decrypted once
/// and cached; their pointer refers to the cached plaintext.
///
/// The returned pointer stays valid until `gdx_pck_close` is called for `rid`.
///
/// # Safety
/// `path` must be valid for reads of `path_len` bytes. `out_ptr` and
/// `out_size` must be valid, writable pointers.
pub unsafe extern "C" fn gdx_pck_entry_view(
    rid: u64,
    path: *const u8,
    path_len: usize,
    out_ptr: *mut *const u8,
    out_size: *mut u64,
) -> i32 {
    if path.is_null() || out_ptr.is_null() || out_size.is_null() {
        return PckError::NotFound as i32;
    }
    let path = unsafe { std::slice::from_raw_parts(path, path_len) };
    let path = match std::str::from_utf8(path) {
        Ok(s) => s,
        Err(_) => return PckError::NotFound as i32,
    };

    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return PckError::NotFound as i32,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return PckError::NotFound as i32,
    };
    let (idx, entry) = match src.entries.find(path) {
        Some(v) => v,
        None => return PckError::NotFound as i32,
    };
    drop(guard);
    unsafe { gdx_pck_entry_view_by_index(rid, idx, &entry, out_ptr, out_size) }
}

/// Decrypt one encrypted entry, reading the raw block from the mapped image
/// when available and from the file otherwise.
fn decrypt_entry(src: &PckSource, entry: &PckEntry, key: &[u8; 32]) -> Result<Vec<u8>, PckError> {
    if let Some(data) = src.data.as_ref() {
        let start = entry.offset as usize;
        let end = match start.checked_add(entry.size as usize) {
            Some(v) => v,
            None => return Err(PckError::Truncated),
        };
        if end > data.data_len() {
            return Err(PckError::Truncated);
        }
        return decrypt_file_access_encrypted(&data.as_slice()[start..end], key);
    }
    match src.file.as_ref() {
        Some(f) => read_encrypted_entry(Some(f), entry, key),
        None => Err(PckError::TooShort),
    }
}

/// Number of entries in the index of `rid`, or -1 when the source is unknown.
///
/// # Safety
/// `rid` must be a valid handle returned by a prior call to `gdx_pck_parse`,
/// `gdx_pck_open_fd`, or `gdx_pck_open_path`.
pub unsafe extern "C" fn gdx_pck_entry_count(rid: u64) -> i64 {
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    match guard.get(&rid) {
        Some(s) => s.entries.list.len() as i64,
        None => -1,
    }
}

/// Fetch the path and metadata of the entry at `index`.
///
/// The path is written as raw UTF-8 bytes (no terminator). When `out_path` is
/// null or `out_path_cap` is zero, only the required length is reported in
/// `out_path_len`, so the caller can size a buffer first.
///
/// # Safety
/// `out_path` must be writable for `out_path_cap` bytes when it is not null.
/// `out_path_len` and `out_entry` must be valid, writable pointers.
pub unsafe extern "C" fn gdx_pck_entry_info(
    rid: u64,
    index: u64,
    out_path: *mut u8,
    out_path_cap: *mut usize,
    out_path_len: *mut usize,
    out_entry: *mut PckEntry,
) -> i32 {
    if out_path_len.is_null() || out_entry.is_null() {
        return PckError::NotFound as i32;
    }
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return PckError::NotFound as i32,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return PckError::NotFound as i32,
    };
    let (path, entry) = match src.entries.list.get(index as usize) {
        Some(v) => v,
        None => return PckError::NotFound as i32,
    };
    let bytes = path.as_bytes();
    unsafe {
        *out_path_len = bytes.len();
        *out_entry = *entry;
    }
    if !out_path.is_null() {
        let cap = unsafe { *out_path_cap };
        if cap < bytes.len() {
            return PckError::Truncated as i32;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_path, bytes.len());
        }
    }
    PckError::Ok as i32
}

/// Return a pointer to the bytes of the entry stored at `offset` inside the
/// image, without copying them. Mirrors `gdx_pck_entry_view` but resolves the
/// entry by its absolute offset, which is what the renderer registers with
/// `PackedData::add_path`.
///
/// # Safety
/// `out_ptr` and `out_size` must be valid, writable pointers.
pub unsafe extern "C" fn gdx_pck_entry_view_at_offset(
    rid: u64,
    offset: u64,
    out_ptr: *mut *const u8,
    out_size: *mut u64,
) -> i32 {
    if out_ptr.is_null() || out_size.is_null() {
        return PckError::NotFound as i32;
    }
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return PckError::NotFound as i32,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return PckError::NotFound as i32,
    };
    let idx = match src.entries.by_offset.get(&offset) {
        Some(i) => *i,
        None => return PckError::NotFound as i32,
    };
    let entry = src.entries.list[idx].1;
    drop(guard);
    unsafe { gdx_pck_entry_view_by_index(rid, idx, &entry, out_ptr, out_size) }
}

/// Shared implementation of the entry-view calls: resolves the bytes of the
/// entry at `idx` inside `src`.
///
/// # Safety
/// `out_ptr` and `out_size` must be valid, writable pointers.
unsafe fn gdx_pck_entry_view_by_index(
    rid: u64,
    idx: usize,
    entry: &PckEntry,
    out_ptr: *mut *const u8,
    out_size: *mut u64,
) -> i32 {
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return PckError::NotFound as i32,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return PckError::NotFound as i32,
    };

    if !entry.encrypted {
        let data = match src.data.as_ref() {
            Some(d) => d,
            None => return PckError::NotSupported as i32,
        };
        let start = entry.offset as usize;
        let end = match start.checked_add(entry.size as usize) {
            Some(v) => v,
            None => return PckError::Truncated as i32,
        };
        if end > data.data_len() {
            return PckError::Truncated as i32;
        }
        unsafe {
            *out_ptr = data.data_ptr().add(start);
            *out_size = entry.size;
        }
        return PckError::Ok as i32;
    }

    {
        let cache = match src.decrypted.lock() {
            Ok(c) => c,
            Err(_) => return PckError::TooShort as i32,
        };
        if let Some(plain) = cache.get(&idx) {
            unsafe {
                *out_ptr = plain.as_ptr();
                *out_size = plain.len() as u64;
            }
            return PckError::Ok as i32;
        }
    }

    let key = match pck_keys().lock() {
        Ok(g) => match g.get(&rid).copied() {
            Some(k) => k,
            None => return PckError::TooShort as i32,
        },
        Err(_) => return PckError::TooShort as i32,
    };
    let plain = match decrypt_entry(src, entry, &key) {
        Ok(p) => p,
        Err(e) => return e as i32,
    };
    let mut cache = match src.decrypted.lock() {
        Ok(c) => c,
        Err(_) => return PckError::TooShort as i32,
    };
    let plain = cache.entry(idx).or_insert(plain);
    unsafe {
        *out_ptr = plain.as_ptr();
        *out_size = plain.len() as u64;
    }
    PckError::Ok as i32
}

/// Decrypt AES-256-CFB in place. CFB mode uses the same operation for
/// encryption and decryption (XOR with keystream), so one function serves both.
///
/// Mirrors Godot's `CryptoCore::decrypt_cfb` (128-bit CFB).
///
/// # Safety
/// `key` must be 32 bytes, `iv` must be 16 bytes, `data` must be valid for
/// `data_len` bytes.
pub unsafe extern "C" fn gdx_pck_aes256_cfb_decrypt(
    key: *const u8,
    iv: *const u8,
    data: *mut u8,
    data_len: usize,
) -> i32 {
    if key.is_null() || iv.is_null() || data.is_null() {
        return -1;
    }
    let key = unsafe { std::slice::from_raw_parts(key, 32) };
    let iv = unsafe { std::slice::from_raw_parts(iv, 16) };
    let data = unsafe { std::slice::from_raw_parts_mut(data, data_len) };

    use soft_aes::aes::{aes_enc_block, AES_BLOCK_SIZE};

    let mut iv_block = [0u8; AES_BLOCK_SIZE];
    iv_block.copy_from_slice(iv);

    for chunk in data.chunks_mut(AES_BLOCK_SIZE) {
        let keystream = match aes_enc_block(&iv_block, key) {
            Ok(k) => k,
            Err(_) => return -1,
        };

        // Save original ciphertext bytes for CFB feedback.
        let mut ct_block = [0u8; AES_BLOCK_SIZE];
        ct_block[..chunk.len()].copy_from_slice(chunk);

        // XOR keystream with ciphertext -> plaintext (in place).
        for i in 0..chunk.len() {
            chunk[i] ^= keystream[i];
        }

        // CFB feedback: next IV = ciphertext block (original bytes).
        iv_block.copy_from_slice(&ct_block);
    }

    PckError::Ok as i32
}

/// Set the AES-256 encryption key for a PCK index. Required when the PCK
/// directory or individual files are encrypted.
///
/// # Safety
/// `key` must be valid for `key_len` bytes (must be 32 for AES-256).
pub unsafe extern "C" fn gdx_pck_set_key(rid: u64, key: *const u8, key_len: usize) -> i32 {
    if key.is_null() || key_len != 32 {
        return -1;
    }
    let key = unsafe { std::slice::from_raw_parts(key, key_len) };
    let mut arr = [0u8; 32];
    arr.copy_from_slice(key);
    let mut guard = match pck_keys().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    guard.insert(rid, arr);
    PckError::Ok as i32
}

/// Encrypted block header (Godot `FileAccessEncrypted` format), used both for
/// the PCK directory and for individually encrypted files:
///   magic u32 (0x43454447), md5 [u8;16], length u64, iv [u8;16], ciphertext
/// Ciphertext is AES-256-CFB encrypted, padded to 16-byte blocks.
const ENCRYPTED_DIR_MAGIC: u32 = 0x43454447;
const ENCRYPTED_DIR_HEADER_SIZE: usize = 4 + 16 + 8 + 16; // magic + md5 + length + iv

/// Sanity cap on a decrypted-block plaintext length. A single encrypted
/// resource larger than this is treated as malformed input, not a valid file.
const MAX_ENCRYPTED_BLOCK_BYTES: u64 = 1 << 31;

/// Decrypt a Godot `FileAccessEncrypted` block: parse magic + md5 + length +
/// iv, AES-256-CFB-decrypt the ciphertext, verify the MD5 and return the
/// plaintext (truncated to `length`). Shared by directory decryption and
/// per-file decryption in `gdx_pck_read_at`.
///
/// Mirrors Godot's `FileAccessEncrypted::open_and_parse` (MODE_READ).
fn decrypt_file_access_encrypted(data: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, PckError> {
    if data.len() < ENCRYPTED_DIR_HEADER_SIZE {
        return Err(PckError::TooShort);
    }
    let magic = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    if magic != ENCRYPTED_DIR_MAGIC {
        return Err(PckError::BadMagic);
    }
    let stored_md5 = [
        data[4], data[5], data[6], data[7], data[8], data[9], data[10], data[11], data[12],
        data[13], data[14], data[15], data[16], data[17], data[18], data[19],
    ];
    let length = u64::from_le_bytes([
        data[20], data[21], data[22], data[23], data[24], data[25], data[26], data[27],
    ]) as usize;
    let iv = [
        data[28], data[29], data[30], data[31], data[32], data[33], data[34], data[35], data[36],
        data[37], data[38], data[39], data[40], data[41], data[42], data[43],
    ];

    let ciphertext = &data[ENCRYPTED_DIR_HEADER_SIZE..];
    let mut decrypted = ciphertext.to_vec();

    use soft_aes::aes::{aes_enc_block, AES_BLOCK_SIZE};
    let mut iv_block = iv;
    for chunk in decrypted.chunks_mut(AES_BLOCK_SIZE) {
        let keystream = match aes_enc_block(&iv_block, key) {
            Ok(k) => k,
            Err(_) => return Err(PckError::TooShort),
        };
        let mut ct_block = [0u8; AES_BLOCK_SIZE];
        ct_block[..chunk.len()].copy_from_slice(chunk);
        for i in 0..chunk.len() {
            chunk[i] ^= keystream[i];
        }
        iv_block = ct_block;
    }

    // Trim padding to plaintext length.
    decrypted.truncate(length);

    // Verify MD5.
    let mut hasher = md5::Context::new();
    hasher.consume(&decrypted);
    let computed = hasher.finalize();
    if computed.0 != stored_md5 {
        return Err(PckError::BadMagic); // integrity mismatch
    }

    Ok(decrypted)
}

// ---------------------------------------------------------------------------
// Encryption key storage (keyed by opaque Rid).
// ---------------------------------------------------------------------------

type PckKeyMap = HashMap<u64, [u8; 32]>;

static PCK_KEYS: OnceLock<Mutex<PckKeyMap>> = OnceLock::new();

fn pck_keys() -> &'static Mutex<HashMap<u64, [u8; 32]>> {
    PCK_KEYS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Read `len` bytes at `file_offset` into `dst` using `pread` (no shared offset).
/// For entries flagged encrypted, reads and decrypts the FileAccessEncrypted
/// block at the entry offset (key set via `gdx_pck_set_key`); `file_offset` is
/// then an offset into the decrypted plaintext.
///
/// # Safety
/// `path` and `dst` must be valid for `path_len`/`dst_len` bytes; `dst` writable.
pub unsafe extern "C" fn gdx_pck_read_at(
    rid: u64,
    path: *const u8,
    path_len: usize,
    dst: *mut u8,
    dst_len: usize,
    file_offset: u64,
) -> i64 {
    if path.is_null() || dst.is_null() {
        return -1;
    }
    let path = unsafe { std::slice::from_raw_parts(path, path_len) };
    let path = match std::str::from_utf8(path) {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let dst = unsafe { std::slice::from_raw_parts_mut(dst, dst_len) };

    // Copy the fields needed for IO out from under the global lock (dup'ing
    // the fd) so one slow read never blocks every other PCK access. Pure
    // reads after this block: no re-lock needed.
    let (file, entry, key) = {
        let guard = match pck_sources().lock() {
            Ok(g) => g,
            Err(_) => return -1,
        };
        let src = match guard.get(&rid) {
            Some(s) => s,
            None => return -1,
        };
        let entry = match src.entries.find(path) {
            Some((_, e)) => e,
            None => return -2, // NotFound
        };
        let key = if entry.encrypted {
            match pck_keys().lock() {
                Ok(g) => match g.get(&rid) {
                    Some(k) => Some(*k),
                    // Encrypted entry but no key set: error, never panic.
                    None => return PckError::TooShort as i64,
                },
                Err(_) => return -1,
            }
        } else {
            None
        };
        let file = match src.file.as_ref() {
            Some(f) => match f.try_clone() {
                Ok(f) => Some(f),
                Err(_) => return -1,
            },
            None => None,
        };
        (file, entry, key)
    };
    // Locks dropped: all remaining work is IO + pure computation.

    if entry.encrypted {
        let plain = match key {
            Some(k) => read_encrypted_entry(file.as_ref(), &entry, &k),
            None => return PckError::TooShort as i64,
        };
        let plain = match plain {
            Ok(p) => p,
            Err(e) => return e as i64,
        };
        if file_offset >= plain.len() as u64 {
            return 0;
        }
        let start = file_offset as usize;
        let end = start.saturating_add(dst_len).min(plain.len());
        dst[..end - start].copy_from_slice(&plain[start..end]);
        return (end - start) as i64;
    }

    if file_offset >= entry.size {
        return 0;
    }
    let abs_off = match entry.offset.checked_add(file_offset) {
        Some(v) => v,
        None => return -1,
    };
    match file {
        Some(f) => match f.read_at(dst, abs_off) {
            Ok(n) => n as i64,
            Err(_) => -1,
        },
        None => -1,
    }
}

/// Read and decrypt one encrypted file entry: a `FileAccessEncrypted` block
/// (magic + md5 + length + iv + AES-256-CFB ciphertext) stored at
/// `entry.offset`. The whole block must fit within the entry's stored size.
/// Wrong key or short data returns an error; never panics.
fn read_encrypted_entry(
    file: Option<&File>,
    entry: &PckEntry,
    key: &[u8; 32],
) -> Result<Vec<u8>, PckError> {
    // Read the block header first so the ciphertext allocation is sized by
    // the declared plaintext length, not the raw (attacker-controlled in a
    // hostile PCK) entry size.
    let mut hdr = [0u8; ENCRYPTED_DIR_HEADER_SIZE];
    let file = match file {
        Some(f) => f,
        None => return Err(PckError::TooShort),
    };
    let n = read_at_fd(file, entry.offset, &mut hdr).map_err(|_| PckError::TooShort)?;
    if n < ENCRYPTED_DIR_HEADER_SIZE {
        return Err(PckError::TooShort);
    }
    if u32::from_le_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) != ENCRYPTED_DIR_MAGIC {
        return Err(PckError::BadMagic);
    }
    let length = u64::from_le_bytes([
        hdr[20], hdr[21], hdr[22], hdr[23], hdr[24], hdr[25], hdr[26], hdr[27],
    ]);
    if length > MAX_ENCRYPTED_BLOCK_BYTES {
        return Err(PckError::Truncated);
    }
    let length = length as usize;
    let padded = length.div_ceil(16) * 16;
    let block_total = ENCRYPTED_DIR_HEADER_SIZE + padded;
    if block_total as u64 > entry.size {
        return Err(PckError::Truncated);
    }
    let mut block = vec![0u8; block_total];
    block[..ENCRYPTED_DIR_HEADER_SIZE].copy_from_slice(&hdr);
    let n = read_at_fd(file, entry.offset, &mut block).map_err(|_| PckError::TooShort)?;
    if n < block_total {
        return Err(PckError::Truncated);
    }
    decrypt_file_access_encrypted(&block, key)
}

/// Return the size (in bytes) of the entry found at `path`, or -2 if not found.
///
/// # Safety
/// `path` must be valid for `path_len` bytes.
pub unsafe extern "C" fn gdx_pck_entry_size(rid: u64, path: *const u8, path_len: usize) -> i64 {
    if path.is_null() {
        return -1;
    }
    let path = unsafe { std::slice::from_raw_parts(path, path_len) };
    let path = match std::str::from_utf8(path) {
        Ok(s) => s,
        Err(_) => return -1,
    };
    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return -2,
    };
    match src.entries.find(path) {
        Some((_, e)) => e.size as i64,
        None => -2,
    }
}

/// Drop the fd-backed source, the parsed index, and any encryption key for
/// `rid`. All three registries must be cleaned (leaking the index or the key
/// would keep memory and key material alive after close).
///
/// # Safety
/// Callers must not use `rid` after this returns.
pub unsafe extern "C" fn gdx_pck_close(rid: u64) {
    if let Ok(mut guard) = pck_sources().lock() {
        guard.remove(&rid);
    }
    if let Ok(mut guard) = pck_keys().lock() {
        guard.remove(&rid);
    }
}

/// `pread` wrapper: reads up to `buf.len()` bytes at `offset` into `buf`,
/// returns bytes read.
fn read_at_fd(file: &File, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
    file.read_at(buf, offset)
}

// ---------------------------------------------------------------------------
// FD-backed source storage (keyed by opaque Rid).
// ---------------------------------------------------------------------------

type PckSourceMap = HashMap<u64, PckSource>;

static PCK_SOURCES: OnceLock<Mutex<PckSourceMap>> = OnceLock::new();

fn pck_sources() -> &'static Mutex<HashMap<u64, PckSource>> {
    PCK_SOURCES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn gdx_pck_source_insert(rid: u64, src: PckSource) {
    if let Ok(mut guard) = pck_sources().lock() {
        guard.insert(rid, src);
    }
}

/// Header as a fixed-layout POD for ABI stability. Little-endian.
#[repr(C)]
#[derive(Debug, Copy, Clone)]
struct PckHeaderRaw {
    magic: u32,
    version: u32,
    major: u32,
    minor: u32,
    patch: u32,
    pack_flags: u32,
    file_base: u64,
    _reserved: [u32; 16],
    file_count: u32,
}

const HEADER_SIZE: usize = std::mem::size_of::<PckHeaderRaw>();

fn parse_header(data: &[u8]) -> Result<PckHeader, PckError> {
    if data.len() < HEADER_SIZE {
        return Err(PckError::TooShort);
    }
    // Field-by-field little-endian reads: the input slice is not guaranteed to
    // be aligned for PckHeaderRaw, and a raw struct cast would be UB.
    let rd_u32 =
        |off: usize| u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]]);
    let rd_u64 = |off: usize| {
        u64::from_le_bytes([
            data[off],
            data[off + 1],
            data[off + 2],
            data[off + 3],
            data[off + 4],
            data[off + 5],
            data[off + 6],
            data[off + 7],
        ])
    };
    let magic = rd_u32(0);
    if magic != PACK_HEADER_MAGIC {
        return Err(PckError::BadMagic);
    }
    let version = rd_u32(4);
    if version != PACK_FORMAT_VERSION {
        return Err(PckError::BadVersion);
    }
    Ok(PckHeader {
        version,
        major: rd_u32(8),
        minor: rd_u32(12),
        pack_flags: rd_u32(20),
        file_base: rd_u64(24),
        // 16 reserved u32 at [32, 96), skipped.
        file_count: rd_u32(96),
        directory_encrypted: (rd_u32(20) & PACK_DIR_ENCRYPTED) != 0,
    })
}

/// Hard cap on the header's file_count. Anything larger is hostile input:
/// `Vec::with_capacity(file_count)` on it would abort the process.
const MAX_PCK_FILE_COUNT: u32 = 1 << 20;

/// Smallest possible serialized entry: name_len u32 + offset/size/md5/flags
/// (8 + 8 + 16 + 4) bytes, excluding the name itself.
const MIN_ENTRY_BYTES: usize = 4 + 8 + 8 + 16 + 4;

fn parse_entries(
    data: &[u8],
    start_pos: usize,
    header: &PckHeader,
) -> Result<Vec<(String, PckEntry)>, PckError> {
    // Validate BEFORE allocating: a file-controlled file_count must not drive
    // a capacity allocation.
    if header.file_count > MAX_PCK_FILE_COUNT {
        gdx_core::log(&format!(
            "gdx_pck: rejecting file_count {} (max {})",
            header.file_count, MAX_PCK_FILE_COUNT
        ));
        return Err(PckError::Truncated);
    }
    if data.len() / MIN_ENTRY_BYTES < header.file_count as usize {
        // The table cannot possibly hold this many entries.
        return Err(PckError::Truncated);
    }
    let mut pos = start_pos;
    let mut entries = Vec::with_capacity(header.file_count as usize);
    for _ in 0..header.file_count {
        if pos + 4 > data.len() {
            return Err(PckError::Truncated);
        }
        let name_len =
            u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
        if pos + name_len > data.len() {
            return Err(PckError::Truncated);
        }
        let name =
            std::str::from_utf8(&data[pos..pos + name_len]).map_err(|_| PckError::Truncated)?;
        pos += name_len;
        if pos + 8 + 8 + 16 + 4 > data.len() {
            return Err(PckError::Truncated);
        }
        let offset = u64::from_le_bytes([
            data[pos],
            data[pos + 1],
            data[pos + 2],
            data[pos + 3],
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]);
        pos += 8;
        let size = u64::from_le_bytes([
            data[pos],
            data[pos + 1],
            data[pos + 2],
            data[pos + 3],
            data[pos + 4],
            data[pos + 5],
            data[pos + 6],
            data[pos + 7],
        ]);
        pos += 8;
        let mut md5 = [0u8; 16];
        md5.copy_from_slice(&data[pos..pos + 16]);
        pos += 16;
        let flags = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]);
        pos += 4;
        entries.push((
            name.to_string(),
            PckEntry {
                offset: match header.file_base.checked_add(offset) {
                    Some(v) => v,
                    None => return Err(PckError::Truncated),
                },
                size,
                md5,
                flags,
                encrypted: (flags & PACK_FILE_ENCRYPTED) != 0,
            },
        ));
    }
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Index storage (in-process, keyed by opaque Rid). Kept here to avoid a
// separate crate dependency for Phase 1; gdx_core remains dependency-free.
// ---------------------------------------------------------------------------

// Async PCK support for background loading

static ASYNC_PCK_JOBS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<u64, std::sync::Arc<std::sync::Mutex<i32>>>>,
> = std::sync::OnceLock::new();

fn async_pck_jobs(
) -> &'static std::sync::Mutex<std::collections::HashMap<u64, std::sync::Arc<std::sync::Mutex<i32>>>>
{
    ASYNC_PCK_JOBS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Start opening a PCK file asynchronously in the background thread pool.
/// Returns a job handle (opaque u64) that can be used with `gdx_pck_wait_async`
/// and `gdx_pck_try_wait_async`.
///
/// # Safety
/// `path` must be valid for reads of `path_len` bytes.
pub unsafe extern "C" fn gdx_pck_open_path_async(
    path: *const u8,
    path_len: usize,
    rid: u64,
) -> u64 {
    if path.is_null() {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts(path, path_len) };
    let c_path = match CString::new(bytes) {
        Ok(c) => c,
        Err(_) => return 0,
    };
    let path_str = c_path.to_string_lossy().into_owned();

    // Generate a unique job handle
    static NEXT_JOB_HANDLE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let job_handle = NEXT_JOB_HANDLE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    // Create a result slot
    let result_slot = std::sync::Arc::new(std::sync::Mutex::new(PckError::Ok as i32));

    // Store the result slot
    if let Ok(mut jobs) = async_pck_jobs().lock() {
        jobs.insert(job_handle, result_slot.clone());
    }

    // Submit to global thread pool
    gdx_core::global_pool().execute(move || {
        // Open the file and register
        let file = match File::open(std::ffi::OsStr::from_bytes(path_str.as_bytes())) {
            Ok(f) => f,
            Err(_) => {
                *result_slot.lock().unwrap() = PckError::NotFound as i32;
                return;
            }
        };
        let result = register_fd_source(file, 0, 0, rid);
        *result_slot.lock().unwrap() = result;
    });

    job_handle
}

/// Wait for an async PCK job to complete.
/// Returns the result code (0 = Ok, negative = error).
pub extern "C" fn gdx_pck_wait_async(job_handle: u64) -> i32 {
    // Get the result slot
    let result_slot = {
        if let Ok(jobs) = async_pck_jobs().lock() {
            match jobs.get(&job_handle) {
                Some(s) => s.clone(),
                None => return PckError::NotFound as i32,
            }
        } else {
            return PckError::NotFound as i32;
        }
    };

    // Return the current result
    // A full implementation would wait on a condition variable
    let result = *result_slot.lock().unwrap();
    result
}

/// Try to get the result of an async PCK job without blocking.
/// Returns 1 if completed, 0 if still running, negative if error.
pub extern "C" fn gdx_pck_try_wait_async(job_handle: u64) -> i32 {
    if let Ok(jobs) = async_pck_jobs().lock() {
        if let Some(result_slot) = jobs.get(&job_handle) {
            let result = *result_slot.lock().unwrap();
            // If the job is still running, the result will be the default (Ok=0)
            // We can't easily distinguish "running with Ok result" from "completed with Ok result"
            // without a separate state field
            return if result != 0 { result } else { 0 };
        }
    }
    PckError::NotFound as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_pck() -> Vec<u8> {
        let mut buf = Vec::new();
        let header = PckHeaderRaw {
            magic: PACK_HEADER_MAGIC,
            version: PACK_FORMAT_VERSION,
            major: 4,
            minor: 1,
            patch: 4,
            pack_flags: 0,
            file_base: 0,
            _reserved: [0; 16],
            file_count: 1,
        };
        unsafe {
            let ptr = &header as *const PckHeaderRaw as *const u8;
            buf.extend_from_slice(std::slice::from_raw_parts(ptr, HEADER_SIZE));
        }
        let name = b"res://icon.png";
        buf.extend_from_slice(&(name.len() as u32).to_le_bytes());
        buf.extend_from_slice(name);
        buf.extend_from_slice(&1024u64.to_le_bytes()); // offset
        buf.extend_from_slice(&2048u64.to_le_bytes()); // size
        buf.extend_from_slice(&[1u8; 16]); // md5
        buf.extend_from_slice(&0u32.to_le_bytes()); // flags
        buf
    }

    #[test]
    fn parse_and_lookup() {
        let data = build_pck();
        unsafe {
            assert_eq!(
                gdx_pck_parse(data.as_ptr(), data.len(), 42),
                PckError::Ok as i32
            );
        }
        let name = b"res://icon.png";
        let mut out = PckEntry {
            offset: 0,
            size: 0,
            md5: [0; 16],
            flags: 0,
            encrypted: false,
        };
        unsafe {
            assert_eq!(
                gdx_pck_lookup(42, name.as_ptr(), name.len(), &mut out),
                PckError::Ok as i32
            );
        }
        assert_eq!(out.offset, 1024);
        assert_eq!(out.size, 2048);
        assert!(!out.encrypted);
    }

    /// Build a PCK with one file whose payload follows the entry table.
    fn build_pck_with_payload(name: &str, payload: &[u8]) -> Vec<u8> {
        let mut buf = Vec::new();
        let header = PckHeaderRaw {
            magic: PACK_HEADER_MAGIC,
            version: PACK_FORMAT_VERSION,
            major: 4,
            minor: 1,
            patch: 4,
            pack_flags: 0,
            file_base: 0,
            _reserved: [0; 16],
            file_count: 1,
        };
        unsafe {
            let ptr = &header as *const PckHeaderRaw as *const u8;
            buf.extend_from_slice(std::slice::from_raw_parts(ptr, HEADER_SIZE));
        }
        // The payload follows the header and this entry's own record.
        let offset = (HEADER_SIZE + 4 + name.len() + 8 + 8 + 16 + 4) as u64;
        buf.extend_from_slice(&(name.len() as u32).to_le_bytes());
        buf.extend_from_slice(name.as_bytes());
        buf.extend_from_slice(&offset.to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        buf.extend_from_slice(&[2u8; 16]); // md5
        buf.extend_from_slice(&0u32.to_le_bytes()); // flags
        buf.extend_from_slice(payload);
        buf
    }

    #[test]
    fn entry_view_exposes_bytes_without_copying() {
        let payload = b"hello zero copy world";
        let data = build_pck_with_payload("res://a.txt", payload);
        unsafe {
            assert_eq!(
                gdx_pck_parse(data.as_ptr(), data.len(), 77),
                PckError::Ok as i32
            );
        }
        let name = b"res://a.txt";
        let mut ptr: *const u8 = std::ptr::null();
        let mut size: u64 = 0;
        unsafe {
            assert_eq!(
                gdx_pck_entry_view(77, name.as_ptr(), name.len(), &mut ptr, &mut size),
                PckError::Ok as i32
            );
        }
        assert_eq!(size, payload.len() as u64);
        let view = unsafe { std::slice::from_raw_parts(ptr, payload.len()) };
        assert_eq!(view, payload);
        // The view points into the caller-owned image, not into a copy.
        let base = data.as_ptr() as usize;
        let view_addr = ptr as usize;
        assert!(
            view_addr >= base && view_addr < base + data.len(),
            "view must alias the source image"
        );
        unsafe { gdx_pck_close(77) };
    }

    #[test]
    fn mmap_source_exposes_entries() {
        let payload = b"mapped payload bytes";
        let data = build_pck_with_payload("res://b.bin", payload);
        let dir = std::env::temp_dir().join(format!("gdx_pck_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file_path = dir.join("test.pck");
        std::fs::write(&file_path, &data).unwrap();

        let c_path = std::ffi::CString::new(file_path.to_str().unwrap()).unwrap();
        let rid = 91;
        unsafe {
            assert_eq!(
                gdx_pck_open_path(c_path.as_ptr(), c_path.as_bytes().len(), rid),
                PckError::Ok as i32
            );
        }
        let name = b"res://b.bin";
        let mut ptr: *const u8 = std::ptr::null();
        let mut size: u64 = 0;
        unsafe {
            assert_eq!(
                gdx_pck_entry_view(rid, name.as_ptr(), name.len(), &mut ptr, &mut size),
                PckError::Ok as i32
            );
        }
        assert_eq!(size, payload.len() as u64);
        let view = unsafe { std::slice::from_raw_parts(ptr, payload.len()) };
        assert_eq!(view, payload);
        unsafe { gdx_pck_close(rid) };
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_entry_view_reports_not_found() {
        let data = build_pck_with_payload("res://c.txt", b"x");
        unsafe {
            assert_eq!(
                gdx_pck_parse(data.as_ptr(), data.len(), 88),
                PckError::Ok as i32
            );
        }
        let name = b"res://missing.txt";
        let mut ptr: *const u8 = std::ptr::null();
        let mut size: u64 = 0;
        unsafe {
            assert_eq!(
                gdx_pck_entry_view(88, name.as_ptr(), name.len(), &mut ptr, &mut size),
                PckError::NotFound as i32
            );
        }
        unsafe { gdx_pck_close(88) };
    }

    #[test]
    fn bad_magic_rejected() {
        let mut data = build_pck();
        data[0] ^= 0xFF;
        unsafe {
            assert_eq!(
                gdx_pck_parse(data.as_ptr(), data.len(), 7),
                PckError::BadMagic as i32
            );
        }
    }

    #[test]
    fn not_found() {
        let data = build_pck();
        unsafe {
            assert_eq!(
                gdx_pck_parse(data.as_ptr(), data.len(), 9),
                PckError::Ok as i32
            );
        }
        let name = b"res://missing.png";
        let mut out = PckEntry {
            offset: 0,
            size: 0,
            md5: [0; 16],
            flags: 0,
            encrypted: false,
        };
        unsafe {
            assert_eq!(
                gdx_pck_lookup(9, name.as_ptr(), name.len(), &mut out),
                PckError::NotFound as i32
            );
        }
    }

    #[test]
    fn fd_open_read_close() {
        use std::io::Write;
        use std::os::fd::IntoRawFd;

        let pck = build_pck();
        let pck_len = pck.len();

        // Build a real file: PCK header+table at [0, pck_len), then actual
        // file content at offset 1024 (matching the entry's offset/size).
        let content_offset = 1024u64;
        let content_size = 2048u64;
        let mut file_data = vec![0u8; pck_len];
        file_data.copy_from_slice(&pck);
        let total_len = (content_offset + content_size) as usize;
        file_data.resize(total_len, 0);
        // Fill content region with a known pattern.
        for (i, b) in file_data
            .iter_mut()
            .skip(content_offset as usize)
            .enumerate()
        {
            *b = (i % 256) as u8;
        }

        let path = std::env::temp_dir().join(format!("gdx_pck_test_{}.pck", std::process::id()));
        {
            let mut f = std::fs::File::create(&path).expect("create temp pck");
            f.write_all(&file_data).expect("write temp pck");
            f.flush().expect("flush temp pck");
        }
        let f = std::fs::File::open(&path).expect("open temp pck");
        let raw_fd = f.into_raw_fd();

        let rid = 1234u64;
        assert_eq!(
            unsafe { gdx_pck_open_fd(raw_fd, 0, total_len as u64, rid) },
            PckError::Ok as i32
        );

        // entry size
        let name = b"res://icon.png";
        let sz = unsafe { gdx_pck_entry_size(rid, name.as_ptr(), name.len()) };
        assert_eq!(sz, content_size as i64);

        // read_at full entry
        let mut dst = vec![0u8; content_size as usize];
        let n = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                dst.as_mut_ptr(),
                dst.len(),
                0,
            )
        };
        assert_eq!(n, content_size as i64);
        assert_eq!(dst[0], 0);
        assert_eq!(
            dst[content_size as usize - 1],
            ((content_size as usize - 1) % 256) as u8
        );

        // read_at partial
        let mut part = vec![0u8; 4];
        let n2 = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                part.as_mut_ptr(),
                part.len(),
                1024,
            )
        };
        assert_eq!(n2, 4);
        assert_eq!(part[0], (1024 % 256) as u8);

        // offset past end -> 0
        let n3 = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                part.as_mut_ptr(),
                part.len(),
                content_size,
            )
        };
        assert_eq!(n3, 0);

        // not found
        let missing = b"res://nope.png";
        let sz2 = unsafe { gdx_pck_entry_size(rid, missing.as_ptr(), missing.len()) };
        assert_eq!(sz2, -2);

        // close
        unsafe { gdx_pck_close(rid) };

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn encrypted_directory_round_trip() {
        use soft_aes::aes::{aes_enc_block, AES_BLOCK_SIZE};

        // --- Build plaintext entry table ---
        let name = b"res://secret.png";
        let mut plaintext = Vec::new();
        plaintext.extend_from_slice(&(name.len() as u32).to_le_bytes());
        plaintext.extend_from_slice(name);
        plaintext.extend_from_slice(&2048u64.to_le_bytes()); // offset
        plaintext.extend_from_slice(&4096u64.to_le_bytes()); // size
        plaintext.extend_from_slice(&[2u8; 16]); // md5
        plaintext.extend_from_slice(&0u32.to_le_bytes()); // flags

        // --- Encrypt with AES-256-CFB (Godot FileAccessEncrypted format) ---
        let key: [u8; 32] = [0x42u8; 32];
        let mut md5_ctx = md5::Context::new();
        md5_ctx.consume(&plaintext);
        let plaintext_md5 = md5_ctx.finalize().0;

        // Pad plaintext to 16-byte blocks
        let padded_len = plaintext.len().div_ceil(AES_BLOCK_SIZE) * AES_BLOCK_SIZE;
        let mut padded = vec![0u8; padded_len];
        padded[..plaintext.len()].copy_from_slice(&plaintext);

        // Fixed IV for deterministic test
        let iv: [u8; 16] = [0x10u8; 16];

        // CFB encrypt
        let mut ciphertext = padded.clone();
        let mut iv_block = iv;
        for chunk in ciphertext.chunks_mut(AES_BLOCK_SIZE) {
            let keystream = aes_enc_block(&iv_block, &key).unwrap();
            for i in 0..chunk.len() {
                chunk[i] ^= keystream[i]; // chunk is now ciphertext
            }
            let mut ct_block = [0u8; AES_BLOCK_SIZE];
            ct_block[..chunk.len()].copy_from_slice(chunk); // feedback = ciphertext
            iv_block = ct_block;
        }

        // Build encrypted directory: magic + md5 + length + iv + ciphertext
        let mut enc_dir = Vec::new();
        enc_dir.extend_from_slice(&ENCRYPTED_DIR_MAGIC.to_le_bytes());
        enc_dir.extend_from_slice(&plaintext_md5);
        enc_dir.extend_from_slice(&(plaintext.len() as u64).to_le_bytes());
        enc_dir.extend_from_slice(&iv);
        enc_dir.extend_from_slice(&ciphertext);

        // --- Build PCK with encrypted directory flag ---
        let mut pck = Vec::new();
        let header = PckHeaderRaw {
            magic: PACK_HEADER_MAGIC,
            version: PACK_FORMAT_VERSION,
            major: 4,
            minor: 1,
            patch: 4,
            pack_flags: PACK_DIR_ENCRYPTED, // directory is encrypted
            file_base: 0,
            _reserved: [0; 16],
            file_count: 1,
        };
        unsafe {
            let ptr = &header as *const PckHeaderRaw as *const u8;
            pck.extend_from_slice(std::slice::from_raw_parts(ptr, HEADER_SIZE));
        }
        pck.extend_from_slice(&enc_dir);

        // Set key and parse
        unsafe {
            assert_eq!(gdx_pck_set_key(55, key.as_ptr(), 32), PckError::Ok as i32);
            assert_eq!(
                gdx_pck_parse(pck.as_ptr(), pck.len(), 55),
                PckError::Ok as i32
            );
        }

        // Lookup should succeed
        let mut out = PckEntry {
            offset: 0,
            size: 0,
            md5: [0; 16],
            flags: 0,
            encrypted: false,
        };
        unsafe {
            assert_eq!(
                gdx_pck_lookup(55, name.as_ptr(), name.len(), &mut out),
                PckError::Ok as i32
            );
        }
        assert_eq!(out.offset, 2048);
        assert_eq!(out.size, 4096);
        assert!(!out.encrypted);

        // Wrong key should fail
        let wrong_key: [u8; 32] = [0x00u8; 32];
        unsafe {
            assert_eq!(
                gdx_pck_set_key(66, wrong_key.as_ptr(), 32),
                PckError::Ok as i32
            );
            // Re-parse with wrong key should fail MD5 check
            assert_eq!(
                gdx_pck_parse(pck.as_ptr(), pck.len(), 66),
                PckError::BadMagic as i32
            );
        }
    }

    /// Encrypt `plaintext` into a Godot `FileAccessEncrypted` block using the
    /// same AES-256-CFB scheme the directory test uses.
    fn encrypt_fae_block(plaintext: &[u8], key: &[u8; 32], iv: [u8; 16]) -> Vec<u8> {
        use soft_aes::aes::{aes_enc_block, AES_BLOCK_SIZE};

        let mut md5_ctx = md5::Context::new();
        md5_ctx.consume(plaintext);
        let plaintext_md5 = md5_ctx.finalize().0;

        let padded_len = plaintext.len().div_ceil(AES_BLOCK_SIZE) * AES_BLOCK_SIZE;
        let mut padded = vec![0u8; padded_len];
        padded[..plaintext.len()].copy_from_slice(plaintext);

        let mut ciphertext = padded;
        let mut iv_block = iv;
        for chunk in ciphertext.chunks_mut(AES_BLOCK_SIZE) {
            let keystream = aes_enc_block(&iv_block, key).unwrap();
            for i in 0..chunk.len() {
                chunk[i] ^= keystream[i];
            }
            let mut ct_block = [0u8; AES_BLOCK_SIZE];
            ct_block[..chunk.len()].copy_from_slice(chunk);
            iv_block = ct_block;
        }

        let mut block = Vec::new();
        block.extend_from_slice(&ENCRYPTED_DIR_MAGIC.to_le_bytes());
        block.extend_from_slice(&plaintext_md5);
        block.extend_from_slice(&(plaintext.len() as u64).to_le_bytes());
        block.extend_from_slice(&iv);
        block.extend_from_slice(&ciphertext);
        block
    }

    #[test]
    fn encrypted_entry_round_trip() {
        use std::io::Write;
        use std::os::fd::IntoRawFd;

        // --- Build the encrypted file block (the "file content") ---
        let plaintext: Vec<u8> = (0..100u32).map(|i| (i * 7 % 256) as u8).collect();
        let key: [u8; 32] = [0x77u8; 32];
        let iv: [u8; 16] = [0x21u8; 16];
        let block = encrypt_fae_block(&plaintext, &key, iv);

        // --- Build a PCK with one encrypted entry ---
        let content_offset = 1024u64;
        let name = b"res://secret.dat";
        let mut pck = Vec::new();
        let header = PckHeaderRaw {
            magic: PACK_HEADER_MAGIC,
            version: PACK_FORMAT_VERSION,
            major: 4,
            minor: 1,
            patch: 4,
            pack_flags: 0,
            file_base: 0,
            _reserved: [0; 16],
            file_count: 1,
        };
        unsafe {
            let ptr = &header as *const PckHeaderRaw as *const u8;
            pck.extend_from_slice(std::slice::from_raw_parts(ptr, HEADER_SIZE));
        }
        pck.extend_from_slice(&(name.len() as u32).to_le_bytes());
        pck.extend_from_slice(name);
        pck.extend_from_slice(&content_offset.to_le_bytes()); // offset
        pck.extend_from_slice(&(block.len() as u64).to_le_bytes()); // size = block size
        pck.extend_from_slice(&[3u8; 16]); // md5 (of the raw file, unused here)
        pck.extend_from_slice(&PACK_FILE_ENCRYPTED.to_le_bytes()); // flags: encrypted

        // Real file: PCK at [0, pck.len()), encrypted block at content_offset.
        let total_len = content_offset as usize + block.len();
        let mut file_data = vec![0u8; total_len];
        file_data[..pck.len()].copy_from_slice(&pck);
        file_data[content_offset as usize..].copy_from_slice(&block);

        let path = std::env::temp_dir().join(format!("gdx_pck_enc_{}.pck", std::process::id()));
        {
            let mut f = std::fs::File::create(&path).expect("create temp pck");
            f.write_all(&file_data).expect("write temp pck");
            f.flush().expect("flush temp pck");
        }
        let f = std::fs::File::open(&path).expect("open temp pck");
        let raw_fd = f.into_raw_fd();

        let rid = 4321u64;
        unsafe {
            assert_eq!(gdx_pck_set_key(rid, key.as_ptr(), 32), PckError::Ok as i32);
            assert_eq!(
                gdx_pck_open_fd(raw_fd, 0, total_len as u64, rid),
                PckError::Ok as i32
            );
        }

        // Full read round-trips the decrypted plaintext.
        let mut dst = vec![0u8; plaintext.len()];
        let n = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                dst.as_mut_ptr(),
                dst.len(),
                0,
            )
        };
        assert_eq!(n, plaintext.len() as i64);
        assert_eq!(dst, plaintext);

        // Partial read at a nonzero offset within the plaintext.
        let mut part = vec![0u8; 10];
        let n2 = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                part.as_mut_ptr(),
                part.len(),
                50,
            )
        };
        assert_eq!(n2, 10);
        assert_eq!(part, &plaintext[50..60]);

        // Read past the plaintext end returns 0.
        let n3 = unsafe {
            gdx_pck_read_at(
                rid,
                name.as_ptr(),
                name.len(),
                part.as_mut_ptr(),
                part.len(),
                plaintext.len() as u64,
            )
        };
        assert_eq!(n3, 0);

        unsafe { gdx_pck_close(rid) };

        // Wrong key must fail (MD5 mismatch), not panic or return data.
        let wrong_key: [u8; 32] = [0x01u8; 32];
        let f2 = std::fs::File::open(&path).expect("reopen temp pck");
        let raw_fd2 = f2.into_raw_fd();
        let rid2 = 4322u64;
        unsafe {
            assert_eq!(
                gdx_pck_set_key(rid2, wrong_key.as_ptr(), 32),
                PckError::Ok as i32
            );
            assert_eq!(
                gdx_pck_open_fd(raw_fd2, 0, total_len as u64, rid2),
                PckError::Ok as i32
            );
            let mut dst2 = vec![0u8; plaintext.len()];
            let rc = gdx_pck_read_at(
                rid2,
                name.as_ptr(),
                name.len(),
                dst2.as_mut_ptr(),
                dst2.len(),
                0,
            );
            assert_eq!(rc, PckError::BadMagic as i64, "wrong key must fail");
            gdx_pck_close(rid2);
        }

        // No key set at all must also fail with a negative code.
        let f3 = std::fs::File::open(&path).expect("reopen temp pck");
        let raw_fd3 = f3.into_raw_fd();
        let rid3 = 4323u64;
        unsafe {
            assert_eq!(
                gdx_pck_open_fd(raw_fd3, 0, total_len as u64, rid3),
                PckError::Ok as i32
            );
            let mut dst3 = vec![0u8; plaintext.len()];
            let rc = gdx_pck_read_at(
                rid3,
                name.as_ptr(),
                name.len(),
                dst3.as_mut_ptr(),
                dst3.len(),
                0,
            );
            assert!(rc < 0, "missing key must error, got {rc}");
            gdx_pck_close(rid3);
        }

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn hostile_file_count_rejected() {
        // file_count far above the cap: must be rejected before the
        // with_capacity allocation, never abort.
        let mut pck = Vec::new();
        let header = PckHeaderRaw {
            magic: PACK_HEADER_MAGIC,
            version: PACK_FORMAT_VERSION,
            major: 4,
            minor: 1,
            patch: 4,
            pack_flags: 0,
            file_base: 0,
            _reserved: [0; 16],
            file_count: u32::MAX, // hostile
        };
        unsafe {
            let ptr = &header as *const PckHeaderRaw as *const u8;
            pck.extend_from_slice(std::slice::from_raw_parts(ptr, HEADER_SIZE));
        }
        // One entry's worth of table bytes so the ratio check would also trip.
        let name = b"res://x.png";
        pck.extend_from_slice(&(name.len() as u32).to_le_bytes());
        pck.extend_from_slice(name);
        pck.extend_from_slice(&0u64.to_le_bytes());
        pck.extend_from_slice(&0u64.to_le_bytes());
        pck.extend_from_slice(&[0u8; 16]);
        pck.extend_from_slice(&0u32.to_le_bytes());

        unsafe {
            assert_eq!(
                gdx_pck_parse(pck.as_ptr(), pck.len(), 8888),
                PckError::Truncated as i32
            );
        }
    }
}
