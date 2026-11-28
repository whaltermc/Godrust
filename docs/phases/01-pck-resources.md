# Phase 1: PCK and resource layer

- [ ] Read `core/io/file_access_pack.*`, `core/io/resource_loader.*`, `platform/android/file_access_android.*`
- [ ] `gdx_pck`: parse 4.1.x PCK (header, file table, alignment, encryption flag, embedded offset)
- [ ] Sources: file path, fd + offset (APK/OBB), mmap; thread-safe reads
- [ ] Path to entry hash map built once at startup; parallel work via a thread pool
- [ ] AES-256 decrypt in Rust (NEON where available)
- [ ] Hook as PackSource/FileAccess replacement for `res://`; keep `user://` on the existing path
- [ ] `gdx_io`: zstd/deflate/gzip, PNG/WebP/JPG decode, OGG/WAV/MP3 decode, font loading
- [ ] BC to RGBA8/ETC2/ASTC CPU fallback with memory budget
- [ ] Async streaming loader with a lock-free path cache
- [ ] Tests: load real PCKs; compare file lists and checksums with the C++ implementation before removing it
- [ ] Benchmark startup and scene load vs baseline
