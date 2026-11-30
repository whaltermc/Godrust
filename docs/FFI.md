# FFI rules

1. Header is generated: `./scripts/gen-ffi-header.sh` (cbindgen) writes `godot/modules/gdx_rust/gdx_ffi.h`. Never hand-edit after the first generation.
2. Only `gdx_ffi` exports symbols. Prefix: `gdx_`.
3. Types: `#[repr(C)]` structs of fixed-width integers/floats, opaque `u64` handles, `(*const u8, usize)` slices.
4. Ownership: buffers returned by Rust are freed by a matching `gdx_*_free`. Buffers passed in are borrowed for the call only.
5. Errors: return `i32` (0 = ok, negative = error code) and write details to a Rust-side log callback registered at init (`gdx_set_log_callback`).
6. Panics: release builds use `panic = "abort"`; install a panic hook at `gdx_init` that logs then aborts. Do not rely on `catch_unwind` in release.
7. Batching: commands are written into a POD command buffer and submitted once. No per-object calls in loops.
8. ABI version: bump `GDX_ABI_VERSION` on any breaking change; C++ checks it at startup.
