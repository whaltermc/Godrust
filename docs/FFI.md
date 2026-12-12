# FFI rules

1. Header: `godot/drivers/wgpu_rd/gdx_rd_ffi.h` is **hand-maintained** and must
   mirror `rust/gdx_ffi/src/consts.rs` exactly (POD layout, constant values).
   Update both in the same change; verify with `./scripts/gen-ffi-header.sh`.
2. Only `gdx_ffi` exports symbols. Prefix: `gdx_rd_`.
3. Types: `#[repr(C)]` structs of fixed-width integers/floats, opaque `u64`
   handles, `(*const u8, usize)` slices. No Godot types.
4. Ids are allocated by the C++ driver (`RenderingDeviceWgpu::next_rid()`) and
   passed through; Rust never allocates ids.
5. Errors: every `gdx_rd_*` function returns `0` on success and a non-zero
   error code otherwise, logging details through the Rust-side log hook.
6. Panics: release builds use `panic = "abort"`; a panic hook at `gdx_rd_init`
   logs then aborts. Do not rely on `catch_unwind` in release.
7. Batching: draw/compute list commands are recorded by C++ into one byte
   stream (`u16 opcode LE + u16 payload size LE + payload` per command,
   opcodes in `rust/gdx_ffi/src/commands.rs`) and submitted once per list.
8. Combined samplers: `SAMPLER_WITH_TEXTURE` uniforms arrive as one FFI row
   per pair — `id` = texture, `id_aux` = sampler; Rust re-splits them to
   binding N (texture) and N+500 (sampler) as reflected from the SPIR-V.
