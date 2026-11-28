//! PCK parsing and indexing. Phase 1.
//! Mirrors Godot 4.1.4 `core/io/file_access_pack.{h,cpp}` format:
//!   header: magic u32, version u32, major u32, minor u32, patch u32,
//!           pack_flags u32, file_base u64, 16 reserved u32, file_count u32
//!   entry : name_len u32, name bytes, offset u64, size u64, md5 [u8;16], flags u32
//! All multi-byte integers are little-endian. Opaque byte buffers only; no
//! Godot types cross this boundary.

use gdx_core::Rid;

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::FromRawFd;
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

/// One fd-backed PCK source. Holds a duped `File` (owned) and its parsed index.
/// Thread-safe reads go through `pread`/`read_at` so multiple threads can read
/// different entries concurrently without seeking a shared file offset.
#[derive(Debug)]
pub struct PckSource {
    file: File,
    #[allow(dead_code)]
    header: PckHeader,
    entries: Vec<(String, PckEntry)>,
    #[allow(dead_code)]
    base_offset: u64, // PCK header offset within the file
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
    let data = unsafe { std::slice::from_raw_parts(data, len) };
    let header = match parse_header(data) {
        Ok(h) => h,
        Err(e) => return e as i32,
    };
    let table = &data[HEADER_SIZE..];
    let table = if header.directory_encrypted {
        let guard = match pck_keys().lock() {
            Ok(g) => g,
            Err(_) => return PckError::TooShort as i32,
        };
        let key = match guard.get(&rid) {
            Some(k) => k,
            None => return PckError::TooShort as i32,
        };
        match decrypt_pck_directory(table, key) {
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
    let idx = PckIndex(Rid(rid));
    gdx_core_index_insert(idx, entries);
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
    let idx = PckIndex(Rid(rid));
    match gdx_core_index_get(idx, path) {
        Some(e) => {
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

    // Read the header at pck_offset.
    let mut header_buf = [0u8; HEADER_SIZE];
    match read_at_fd(&file, pck_offset, &mut header_buf) {
        Ok(_) => {}
        Err(_) => return PckError::TooShort as i32,
    }
    let header = match parse_header(&header_buf) {
        Ok(h) => h,
        Err(e) => return e as i32,
    };

    // Read the whole entry table into memory for indexing.
    let table_start = pck_offset + HEADER_SIZE as u64;
    let remaining = if file_len != 0 {
        file_len - table_start
    } else {
        1 << 24 // 16 MB cap for the entry table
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
        match decrypt_pck_directory(&table, key) {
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
        file,
        header,
        entries,
        base_offset: pck_offset,
    };
    gdx_pck_source_insert(rid, src);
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

/// Encrypted PCK directory header (Godot `FileAccessEncrypted` format):
///   magic u32 (0x43454447), md5 [u8;16], length u64, iv [u8;16], ciphertext
/// Ciphertext is AES-256-CFB encrypted, padded to 16-byte blocks.
const ENCRYPTED_DIR_MAGIC: u32 = 0x43454447;
const ENCRYPTED_DIR_HEADER_SIZE: usize = 4 + 16 + 8 + 16; // magic + md5 + length + iv

/// Decrypt an encrypted PCK directory entry table. Returns the plaintext
/// entry table bytes (unpadded to `length`).
///
/// Mirrors Godot's `FileAccessEncrypted::open_and_parse` (MODE_READ).
fn decrypt_pck_directory(data: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, PckError> {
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

    let guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return -1,
    };
    let src = match guard.get(&rid) {
        Some(s) => s,
        None => return -1,
    };
    let entry = match src.entries.iter().find(|(p, _)| *p == path) {
        Some((_, e)) => *e,
        None => return -2, // NotFound
    };
    if file_offset >= entry.size {
        return 0;
    }
    let abs_off = entry.offset + file_offset;
    match src.file.read_at(dst, abs_off) {
        Ok(n) => n as i64,
        Err(_) => -1,
    }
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
    match src.entries.iter().find(|(p, _)| *p == path) {
        Some((_, e)) => e.size as i64,
        None => -2,
    }
}

/// Drop the fd-backed source and its index entry for `rid`.
///
/// # Safety
/// Callers must not use `rid` after this returns.
pub unsafe extern "C" fn gdx_pck_close(rid: u64) {
    let mut guard = match pck_sources().lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    guard.remove(&rid);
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
    let mut guard = pck_sources().lock().unwrap();
    guard.insert(rid, src);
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
    let raw: &PckHeaderRaw = unsafe { &*(data.as_ptr() as *const PckHeaderRaw) };
    if raw.magic != PACK_HEADER_MAGIC {
        return Err(PckError::BadMagic);
    }
    if raw.version != PACK_FORMAT_VERSION {
        return Err(PckError::BadVersion);
    }
    Ok(PckHeader {
        version: raw.version,
        major: raw.major,
        minor: raw.minor,
        pack_flags: raw.pack_flags,
        file_base: raw.file_base,
        file_count: raw.file_count,
        directory_encrypted: (raw.pack_flags & PACK_DIR_ENCRYPTED) != 0,
    })
}

fn parse_entries(
    data: &[u8],
    start_pos: usize,
    header: &PckHeader,
) -> Result<Vec<(String, PckEntry)>, PckError> {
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
                offset: header.file_base + offset,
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

type PckMap = HashMap<u64, Vec<(String, PckEntry)>>;

static INDEX: OnceLock<Mutex<PckMap>> = OnceLock::new();

fn index() -> &'static Mutex<HashMap<u64, Vec<(String, PckEntry)>>> {
    INDEX.get_or_init(|| Mutex::new(HashMap::new()))
}

fn gdx_core_index_insert(rid: PckIndex, entries: Vec<(String, PckEntry)>) {
    let mut guard = index().lock().unwrap();
    guard.insert(rid.0 .0, entries);
}

fn gdx_core_index_get(rid: PckIndex, path: &str) -> Option<PckEntry> {
    let guard = index().lock().unwrap();
    guard
        .get(&(rid.0 .0))
        .and_then(|v| v.iter().find(|(p, _)| p == path).map(|(_, e)| *e))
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
        use std::io::Write;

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
        let padded_len = (plaintext.len() + AES_BLOCK_SIZE - 1) / AES_BLOCK_SIZE * AES_BLOCK_SIZE;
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
}
