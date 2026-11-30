# Agent rules

## Project
Android-only fork of Godot **4.1.4-stable**, vendored and committed at `./godot` (patched directly — no patch series).
Heavy subsystems are rewritten in Rust. Rendering is wgpu only. Existing games must run unmodified.

## Read first
1. `docs/PROMPT.md` (goals, scope, rules)
2. `docs/ARCHITECTURE.md`, `docs/ANDROID.md`, `docs/FFI.md`
3. The current phase file in `docs/phases/`
4. `tracking/STUBS.md` and `tracking/PROFILE.md`

## Layout
- `godot/` vendored, patched Godot 4.1.4-stable source (committed; edit directly, commit normally)
- `godot/modules/gdx_rust/` C++ glue module (RenderingServerWgpu + FFI glue, part of this repository)
- `rust/` Cargo workspace; `gdx_ffi` is the only crate that exports the C ABI
- `scripts/` setup, build, header generation

## Commands
- Setup: `./scripts/bootstrap.sh` (verifies the vendored engine + module layout)
- Rust only: `cd rust && cargo test --workspace`
- Header: `./scripts/gen-ffi-header.sh`
- Full Android build: `./scripts/build-templates.sh` (env: `ARCH=arm64|x86_64`, `TARGET=template_release|template_debug`, `EXTRA_SCONS_ARGS=...`)

## Rules
- Read the 4.1.4 source before editing a subsystem. Do not invent Godot internals; cite file paths in your notes.
- Work one phase at a time. Do not start the next phase until the current one builds for Android arm64 and its checklist is ticked.
- Keep the C++ implementation behind a flag until parity tests pass, then delete it in the cleanup phase.
- Cross the FFI in batches (command buffers, arrays of POD structs). Never per-object calls in hot loops.
- No Godot types across the FFI. Use `#[repr(C)]` PODs, opaque handles and byte buffers.
- No panics across the FFI: release builds use `panic = "abort"` with a panic hook that logs and aborts. Do not rely on `catch_unwind` in release.
- Stubs must be listed in `tracking/STUBS.md` with a TODO and the RenderingServer method name.
- Every rewrite needs a before/after benchmark on the same scene on a real device. No measurable gain: revert.
- Pin crate versions. No wildcard dependencies. Run `cargo clippy` and `cargo fmt` before finishing a task.
- Show diffs, not prose. Ask before deleting a subsystem other modules depend on.

## Definition of done (per task)
- Builds for `arm64` (`template_release` and `template_debug`)
- Rust tests pass; golden or screenshot tests updated in `tracking/PARITY.md`
- Benchmarks recorded in `tracking/PROFILE.md`
- Engine changes committed in `godot/` as part of this repository

## Do not
- Add desktop platforms, the editor, or non-wgpu renderers back
- Change Godot's public scripting API or file formats
- Commit engine build outputs (the engine's own `.gitignore` in `godot/` handles this)
