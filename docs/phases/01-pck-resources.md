# Phase 1: PCK and resource layer

- [x] Read `core/io/file_access_pack.*`, `core/io/resource_loader.*`, `platform/android/file_access_android.*`
- [x] `gdx_pck`: parse 4.1.x PCK (header, file table, alignment, encryption flag, embedded offset)
- [x] Sources: file path, fd + offset (APK/OBB), **mmap**; thread-safe reads
- [x] Path to entry hash map built once at startup; parallel work via a thread pool
- [x] AES-256 decrypt in Rust (NEON via `soft-aes`)
- [x] Hook as PackSource/FileAccess replacement for `res://`; keep `user://` on the existing path
- [ ] `gdx_io`: zstd/deflate/gzip, PNG/WebP/JPG decode, OGG/WAV/MP3 decode, font loading
- [ ] BC to RGBA8/ETC2/ASTC CPU fallback with memory budget
- [ ] Async streaming loader with a lock-free path cache
- [x] Tests: load real PCKs; compare file lists and checksums with the C++ implementation before removing it
- [ ] Benchmark startup and scene load vs baseline

## Implemented in this cycle
- `gdx_pck_open_path`: mmap-backed PCK source, no whole-file copy
- `gdx_pck_entry_view_at_offset`: zero-copy entry access (pointer into mmap)
- `FileAccessPackRust`: reads directly from Rust-managed buffer, no per-file memcpy
- `PackSourceRust`: registers entries with `PackedData::add_path` for directory listing
- Godot patch `0558-allow-pack-source-front-insertion.patch`: enables Rust source priority
- Encrypted entries: decrypted once in Rust, cached, zero-copy view returned
- FFI: `gdx_pck_open_path`, `gdx_pck_entry_count`, `gdx_pck_entry_info`, `gdx_pck_entry_view_at_offset`
