# Godrust

Android-only fork of **Godot 4.1.4-stable** with a wgpu-backed
`RenderingDevice`. The stock **Forward+** and **Forward Mobile** renderers run
unchanged on top of it — no custom renderer, no RenderingServer rewrite.
Existing Godot games run unmodified; authoring and import stay on stock
Godot 4.1.4 desktop.

## How it works

```
stock Forward+/Mobile renderers  (godot/servers/rendering/renderer_rd/*, unmodified)
            │
   RenderingDevice interface
            │
RenderingDeviceWgpu  (godot/drivers/wgpu_rd/ — C++ registries + command streams)
            │
   gdx_ffi C ABI  (rust/gdx_ffi — hand-maintained POD header: gdx_rd_ffi.h)
            │
  Rust wgpu device  (SPIR-V ingestion, sampler split, formats, pass execution)
```

- The C++ driver implements all `RenderingDevice` pure virtuals, keeps RID
  registries, and records draw/compute lists as byte streams; the Rust side
  owns the wgpu device/queue/surface and replays the streams as passes.
- Godot's own GLSL→SPIR-V compiler output is ingested directly (naga SPIR-V
  parse). Combined `sampler2D` bindings are split into texture-at-N /
  sampler-at-N+500 pairs at shader load and re-joined at bind-group build.
- The `vulkan` driver name is aliased to the wgpu backend at runtime, so
  projects requesting Forward+/Mobile (the stock default on Android) get wgpu
  without any project change.

## Using Godrust (game developers)

### 1. Get the export templates

Download the latest `.tpz` from the
[Releases page](https://github.com/whaltermc/Godrust/releases/latest) (or
build them yourself — see below).

### 2. Install the templates in Godot

1. Open **stock Godot 4.1.4** (desktop).
2. **Editor → Manage Export Templates → Install from file**.
3. Select the downloaded `.tpz`.

### 3. Configure your project for Android export

In **Project → Export → Add → Android**, set:

| Setting | Value |
|---|---|
| Package name | your.game.package |
| Renderer | **Forward Plus** or **Forward Mobile** (both run on wgpu) |
| Architecture | arm64-v8a (x86_64 for emulator) |

### 4. Export and run

```bash
adb install your-game.apk
adb logcat -s godot | head   # check startup logs
```

## What changes vs stock Godot

| Stock Godot 4.1.4 | Godrust |
|---|---|
| Vulkan `RenderingDeviceVulkan` driver | `RenderingDeviceWgpu` (Rust wgpu) driver |
| Forward+, Mobile renderers | unmodified, run on the wgpu RD |
| GLES3 compatibility renderer | not built (`opengl3=no`) |
| Everything else | stock 4.1.4 |

The Godot **4.1.4-stable engine is vendored** in `godot/` (reset to stock and
patched directly — engine changes are normal commits in this repository).

## Subsystem status

| Component | Godot equivalent | State | Notes |
|---|---|---|---|
| `rust/gdx_ffi` | RenderingDevice backend | complete (unit-tested) | wgpu device, SPIR-V ingestion, formats, lists, FFI |
| `godot/drivers/wgpu_rd` | RenderingDeviceVulkan | complete | all pure virtuals implemented; see `tracking/STUBS.md` for wgpu-driven limitations |
| Forward+/Mobile renderers | stock | unmodified | compiled as in stock 4.1.4 |
| Physics, audio, text, input | stock servers | unmodified | |

## Building from source

```bash
git clone https://github.com/whaltermc/Godrust.git && cd Godrust

./scripts/setup-engine.sh      # verify vendored engine + toolchain targets
./scripts/build-templates.sh   # arm64, template_release → godot/bin/*.tpz, *.aar
```

Env knobs: `ARCH=arm64|x86_64`, `TARGET=template_release|template_debug`,
`EXTRA_SCONS_ARGS=...`. Rust-only tests: `cd rust && cargo test -p gdx_ffi`.

The engine build uses `scons platform=android arch=<arch> target=<target>
vulkan=no wgpu=yes opengl3=no`. The Rust staticlib
(`rust/target/<abi>/release/libgdx_ffi.a`) is linked into the template by
`godot/drivers/wgpu_rd/SCsub`.

## Build output

`godot/bin/` after a successful build:

| File | Purpose |
|---|---|
| `*.tpz` | Export template bundle (Godot template manager) |
| `*.aar` | Prebuilt Android library (`org.godotengine:godot-rust`) |

## CI

Every push to `master` builds `arm64-v8a` and `x86_64` templates
(`template_release`) and publishes them to GitHub Releases:

- `v*` tags → versioned release
- master → rolling `latest` pre-release (assets overwritten each build)

## Layout

```
README.md                 this file
CONTRIBUTING.md           how to build and send changes
LICENSE                   MIT license + third-party notices
AGENTS.md                 rules for coding agents
docs/PROMPT.md            master prompt (project rules)
docs/ARCHITECTURE.md      C++/Rust split, ownership, threading
docs/ANDROID.md           Android-specific build notes
docs/FFI.md               C ABI rules
tracking/                 PROFILE.md, STUBS.md, PARITY.md
rust/                     Cargo workspace (gdx_core, gdx_ffi)
godot/                    vendored, patched Godot 4.1.4-stable engine (committed)
godot/drivers/wgpu_rd/    RenderingDeviceWgpu + hand-maintained FFI header
scripts/                  setup, build, doctor, CI setup, header check
.github/workflows/        Android template build (AAR + TPZ) + release publishing
```

## Scripts

| Script | Purpose |
|---|---|
| `setup-engine.sh` | Verify vendored engine layout + Rust targets (idempotent) |
| `build-templates.sh` | Rust → Godot (scons, `wgpu=yes`) → Gradle templates |
| `doctor.sh` | Verify toolchain |
| `ci-setup-engine.sh` | Verify vendored engine layout (used by CI) |
| `gen-ffi-header.sh` | Verify `gdx_rd_ffi.h` matches the Rust PODs (hand-maintained) |

## Third-party

Godot 4.1.4-stable (MIT), wgpu/naga 30.0.2, raw-window-handle 0.6.2. Crate
versions are pinned exactly in `rust/Cargo.toml`. Third-party licenses are
preserved; nothing is relicensed.

## License

MIT. See [LICENSE](LICENSE).
