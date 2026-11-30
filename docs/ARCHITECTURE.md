# Architecture

## Split
- C++ (Godot): scene tree, scripting, import-format knowledge, ShaderLanguage parser, Android platform layer (Java/JNI, input, lifecycle).
- Rust (`rust/`): everything measured as heavy. Crates:
  - `gdx_core`: handles/RIDs, shared POD types, allocators, thread pool
  - `gdx_pck`: PCK parse/index/encryption, fd+offset and mmap reads
  - `gdx_io`: compression, texture/audio/font decoders, async loading
  - `gdx_gpu`: wgpu renderer, render graph, culling, draw lists
  - `gdx_shader`: GLSL to naga to WGSL, pipeline and disk cache
  - `gdx_ffi`: the only crate exporting the C ABI; staticlib

Physics, audio and text shaping use Godot's stock servers (GodotPhysics3D, AudioServer
with the OpenSL driver, TextServerAdvanced) — they work unmodified in this fork. Rust
replacements were evaluated and removed: no measured gain justified the port cost.
- `godot/modules/gdx_rust`: registers `RenderingServerWgpu`, PCK hooks and other server replacements; calls into `gdx_ffi`.

## Data flow (render)
RenderingServer call (C++) -> record into a command buffer (POD) -> one FFI submit per frame/viewport -> Rust renderer builds render graph -> wgpu submit -> present.

## Threading
- Main thread records. Rust render thread executes. Loading uses a Rust thread pool sized from big-core count.
- Anything crossing threads is `Send`; no shared mutable state without a lock-free queue or an explicit mutex.

## Ownership
- Rust owns all GPU and decoded data. C++ holds handles and short-lived views.
- Every pointer passed over the FFI documents who frees it (see FFI.md).
