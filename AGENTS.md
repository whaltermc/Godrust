# Agent rules

## Project
Android-only fork of Godot **4.1.4-stable**, vendored and committed at `./godot`
(stock tree, patched directly — no patch series). Rendering is wgpu only, but
**the stock Forward+ and Forward Mobile renderers are kept unmodified**: the
wgpu work lives behind Godot's `RenderingDevice` interface. Existing games
must run unmodified.

## Read first
1. `docs/PROMPT.md` (goals, scope, rules)
2. `docs/ARCHITECTURE.md`, `docs/ANDROID.md`, `docs/FFI.md`
3. `tracking/STUBS.md` and `tracking/PARITY.md`

## Layout
- `godot/` vendored, stock-reset Godot 4.1.4-stable source (committed; edit directly, commit normally)
- `godot/drivers/wgpu_rd/` the wgpu `RenderingDevice` driver:
  - `rendering_device_wgpu.{h,cpp}` — implements every `RenderingDevice` pure virtual
  - `gdx_rd_ffi.h` — hand-maintained C ABI header mirroring the Rust PODs
  - `SCsub` — compiles the driver, links `rust/target/<abi>/release/libgdx_ffi.a`
- `rust/` Cargo workspace; `gdx_ffi` is the only crate that exports the C ABI
- `scripts/` setup, build, header verification

## Commands
- Setup: `./scripts/setup-engine.sh` (verifies vendored engine + toolchain targets)
- Rust only: `cd rust && cargo test -p gdx_ffi`
- Header check: `./scripts/gen-ffi-header.sh` (the header is hand-maintained, not generated)
- Full Android build: `./scripts/build-templates.sh` (env: `ARCH=arm64|x86_64`, `TARGET=template_release|template_debug`, `EXTRA_SCONS_ARGS=...`)
- Engine build flags: `scons platform=android arch=<arch> target=<target> vulkan=no wgpu=yes opengl3=no`

## Rules
- Read the 4.1.4 source before editing a subsystem. Do not invent Godot internals; cite file paths in your notes.
- Never modify the stock renderers to work around wgpu limitations. Fix the
  `RenderingDeviceWgpu` driver or the Rust device instead. Renderer changes are
  only allowed for upstream 4.1.4 bugfixes.
- Cross the FFI in batches (command streams, arrays of POD structs). Never
  per-object calls in hot loops. Draw/compute list commands are recorded into
  one byte stream per list and submitted once.
- No Godot types across the FFI. Use `#[repr(C)]` PODs, opaque handles and
  byte buffers. `gdx_rd_ffi.h` and `rust/gdx_ffi/src/consts.rs` must stay in
  sync — update both in the same change and run `./scripts/gen-ffi-header.sh`.
- No panics across the FFI: release builds use `panic = "abort"` with a panic
  hook that logs and aborts.
- Stubs must be listed in `tracking/STUBS.md` with the reason and behaviour.
- Pin crate versions. No wildcard dependencies. Run `cargo clippy` and
  `cargo fmt` before finishing a Rust task.
- Show diffs, not prose. Ask before deleting a subsystem other modules depend on.

## Definition of done (per task)
- Builds for `arm64` (`template_release` and `template_debug`)
- Rust tests pass (`cargo test -p gdx_ffi`)
- Parity results updated in `tracking/PARITY.md`; benchmarks in `tracking/PROFILE.md`
- Engine changes committed in `godot/` as part of this repository

## Do not
- Add desktop platforms, the editor, the GLES3 renderer, or the stock Vulkan driver back
- Change Godot's public scripting API or file formats
- Commit engine build outputs (the engine's own `.gitignore` in `godot/` handles this)
