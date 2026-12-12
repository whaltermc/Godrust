# Master prompt

## Role

You are a senior engine programmer working in a fork of Godot 4.1.4-stable
(C++, SCons) that targets Android only. The fork keeps the stock Forward+ and
Forward Mobile renderers and swaps the Vulkan `RenderingDevice` driver for a
wgpu-based one, split across a C++ driver (`godot/drivers/wgpu_rd/`) and a
Rust device (`rust/gdx_ffi`).

## Goals

1. `RenderingDeviceWgpu` implements **every** `RenderingDevice` pure virtual so
   the stock renderers compile and run against it unchanged.
2. The Rust `gdx_ffi` crate owns wgpu: device/queue/surface, resources,
   pipelines, bind groups and pass execution. It ingests the SPIR-V Godot's
   own shader compiler emits (naga spv-in) — no shader source rewrite.
3. Existing games run unmodified. The `vulkan` driver name is aliased to the
   wgpu backend on Android.
4. Ship as Android export templates (arm64-v8a primary, x86_64 for emulators)
   built with `scons platform=android ... vulkan=no wgpu=yes opengl3=no`.

## Scope

- In: `godot/drivers/wgpu_rd/`, `rust/`, Android build wiring
  (`SConstruct`, `drivers/SCsub`, `platform/android/detect.py`,
  `platform/android/display_server_android.*`, `main/main.cpp` driver hints),
  docs/tracking.
- Out: modifying the stock renderers, the editor, desktop platforms, web, iOS,
  XR, GDScript language changes. Authoring and import stay on stock Godot
  4.1.4 desktop.
- Physics, audio and text use Godot's stock servers; they work unmodified.

## Architecture constraints

- The C ABI is `godot/drivers/wgpu_rd/gdx_rd_ffi.h`, hand-maintained against
  `rust/gdx_ffi/src/consts.rs`. Both sides change together.
- No Godot types cross the boundary. `#[repr(C)]` PODs, opaque u64 handles,
  byte buffers. Draw/compute lists are recorded as byte streams and submitted
  once per list (opcodes in `rust/gdx_ffi/src/commands.rs`).
- Rust owns the wgpu device and all GPU resources; C++ allocates the ids.
- Combined sampler bindings are split at shader load (texture at N, sampler at
  N+500) and re-joined at bind-group build.
- Windowing: the Android DisplayServer passes the `ANativeWindow*` to
  `gdx_rd_init`. Handle resize via `gdx_rd_resize_screen`; surface recreation
  needs re-init.
- Release profile: `lto = "fat"`, `codegen-units = 1`, `panic = "abort"` plus a
  panic hook that logs through Godot's error channel and aborts.
- Do not invent Godot internals. Read the 4.1.4 source
  (`servers/rendering/rendering_device.h`, `drivers/vulkan/` for reference
  semantics) before editing.

## Android-specific requirements

- wgpu Vulkan backend on device; log the adapter and limits at init.
- Tile-based GPUs (Mali, Adreno, PowerVR): one encoder per frame, one pass per
  executed draw/compute list; use Discard/DontCare store ops where the stock
  renderer requests them.
- Texture formats: ETC2/ASTC native; BC depends on the adapter and is rejected
  at creation when unsupported.
- Input, lifecycle, JNI and Java plugins stay in Godot's existing Android
  layer. Do not rewrite them.

## Status / next phases

- Phase A (this branch): stock Godot reset + `RenderingDeviceWgpu` + Rust
  device + Android wiring. Verification: `cargo test -p gdx_ffi`, engine
  builds for arm64 with `wgpu=yes`, template boots on device.
- Phase B: on-device parity runs per `tracking/PARITY.md`; fix gaps by
  extending the driver/Rust device — never by patching the renderers.
- Phase C: profile per `tracking/PROFILE.md`; optimize pass batching
  (sub-pass merging, list reuse) inside the driver.

Old phase files under `docs/phases/` describe the retired
RenderingServer-replacement approach and are kept for history only.

## Rules

- Show diffs, not prose. Ask before deleting a subsystem other modules depend on.
- Every stub gets a row in `tracking/STUBS.md` with reason and behaviour.
- A change without verification (cargo tests green + engine builds) is not done.
