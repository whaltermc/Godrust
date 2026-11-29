# Godrust

Android-only fork of **Godot 4.1.4-stable** with a Rust/wgpu renderer. Heavy engine internals
(PCK parsing, decoding, render loop) are rebuilt in Rust; wgpu is the only renderer. Existing
Godot games run unmodified — authoring and import stay on stock Godot 4.1.4 desktop.

## Using Godrust (game developers)

### 1. Get the export templates

Download the latest `.tpz` from the [Releases page](https://github.com/whaltermc/Godrust/releases/latest)
(or build them yourself — see below).

### 2. Install the templates in Godot

1. Open **stock Godot 4.1.4** (desktop).
2. **Editor → Manage Export Templates → Install from file**.
3. Select the downloaded `.tpz`.

### 3. Configure your project for Android export

In **Project → Export → Add → Android**, set:

| Setting | Value |
|---|---|
| Package name | your.game.package |
| Renderer | **Forward Mobile** or **Compatibility** (both map to wgpu at runtime) |
| Architecture | arm64-v8a (x86_64 for emulator) |

### 4. Export and run

**Export Project** produces an `.apk`. Install and run on device:

```bash
adb install your-game.apk
adb logcat -s godot | head   # check startup logs
```

Any rendering method the project was authored with is ignored at runtime — Godrust routes
all rendering through its Rust/wgpu pipeline. Backend priority (Vulkan → GLES → GL) is
selected automatically at startup; the first working backend wins.

### 5. Export an AAR (embedding in your own Android app)

The `.aar` from CI is `org.godotengine:godot-rust`. Add it as a library dependency in
your Gradle project and host the engine view like any Godot Android template.

## What changes vs stock Godot

| Stock Godot 4.1.4 | Godrust |
|---|---|
| Forward+, Mobile, GLES3, RenderingDevice renderers | wgpu (Vulkan → GLES → GL priority) only |
| C++ render loop | Rust render loop via batched C ABI FFI |
| PCK/resource loading in C++ | PCK parse/index/lookup in Rust (`gdx_pck`) |
| Godot shader → GLSL | Godot shader → WGSL via naga (`gdx_shader`) |
| Android export templates | arm64-v8a, x86_64 (`template_release`/`template_debug`) |

The `godot/` tree is **not committed** — every engine change lives as a reviewable patch
in `patches/`. `scripts/setup-engine.sh` clones `4.1.4-stable`, replays the patch series,
and links `godot-module/gdx_rust` into `godot/modules/`.

## Subsystem status

| Crate | Godot equivalent | State | Wired into C++ | Notes |
|---|---|---|---|---|
| `gdx_pck` | FileAccessPack | **Complete** | ✅ | PCK parse/index/lookup; AES-256 encrypted directories + entries; registered as `PackSourceRust` |
| `gdx_gpu` | RenderingServer | **Complete** | ✅ | wgpu context, surfaces, pipelines, textures, buffers, bind groups, cameras, draw lists |
| `gdx_shader` | ShaderCompiler | **Complete** | ✅ | GLSL → naga → WGSL, disk cache keyed by SHA-256 |
| `gdx_io` | ImageLoader | **Wired (BC + formats)** | ✅ | BC1/BC2/BC3 (DXT) textures transcoded to RGBA8 in Rust — mobile GPUs don't support S3TC. All other formats converted to RGBA8. PNG/JPEG/WAV/font decoders ready for further integration |
| `gdx_core` | Core utils | Complete | internal | Utility functions used by other crates |
| `gdx_ffi` | (C ABI layer) | **Complete** | ✅ | The only crate exporting `#[no_mangle]` C symbols |
| `gdx_physics` | PhysicsServer | **Complete (Rust side)** | ❌ | Physics worlds, navmesh, BVH, avoidance (30 exports). Wiring needs `PhysicsServer3D` subclass (247 virtuals) — Phase 5 |
| `gdx_audio` | AudioServer | **Complete (Rust side)** | ❌ | Mixing/resampling (13 exports). Godot's stock OpenSL driver works as-is — wiring is optional |
| `gdx_text` | TextServer | **Complete (Rust side)** | ❌ | Font shaping/glyph atlas (12 exports). Godot's TextServerAdvanced works — wiring is optional |

All crates: `cargo test --workspace` passes (80 tests total across 8 crates).

All 453 `RenderingServer` virtual methods are implemented — none crash. Rendering flows
through wgpu for 2D canvas items and 3D mesh instances.

## Building from source

```bash
git clone https://github.com/whaltermc/Godrust.git && cd Godrust

./scripts/setup-engine.sh      # clone Godot, apply patches, link module
./scripts/build-templates.sh   # arm64, template_release → godot/bin/*.tpz, *.aar
```

Env knobs: `ARCH=arm64|x86_64`, `TARGET=template_release|template_debug`,
`EXTRA_SCONS_ARGS=...`. Rust-only tests: `cd rust && cargo test --workspace`.

## Build output

`godot/bin/` after a successful build:

| File | Purpose |
|---|---|
| `*.tpz` | Export template bundle (Godot template manager) |
| `*.aar` | Prebuilt Android library (`org.godotengine:godot-rust`) |

## CI

Every push to `master` builds `arm64-v8a` and `x86_64` templates (`template_release`)
and publishes them to GitHub Releases:

- `v*` tags → versioned release
- master → rolling `latest` pre-release (assets overwritten each build)

## Layout

```
README.md              this file
CONTRIBUTING.md        how to build and send changes
LICENSE                MIT license + third-party notices
AGENTS.md              rules for coding agents
docs/PROMPT.md         master prompt (project rules and phases)
docs/ARCHITECTURE.md   C++/Rust split, ownership, threading
docs/ANDROID.md        Android-specific build notes
docs/FFI.md            C ABI rules
docs/phases/           one checklist per phase (00-06)
tracking/              PROFILE.md, STUBS.md, PARITY.md
rust/                  Cargo workspace (gdx_* crates)
godot-module/gdx_rust/ Godot SCons module: RenderingServerWgpu + FFI glue
patches/               exported patches against 4.1.4-stable (source of truth)
scripts/               setup, build, doctor, CI setup, patch export, header gen
godot/                 (created by setup) the patched Godot tree — not committed
.github/workflows/     Android template build (AAR + TPZ) + release publishing
```

## Scripts

| Script | Purpose |
|---|---|
| `setup-engine.sh` | Clone Godot 4.1.4-stable, apply patches, link module |
| `build-templates.sh` | Rust → Godot (scons) → Gradle templates |
| `doctor.sh` | Verify toolchain (git, python3, scons, cargo, cbindgen, java 17) |
| `ci-setup-engine.sh` | Fresh engine clone + patches (used by CI) |
| `export-patches.sh` | Diff `godot/` → write one patch per path into `patches/` |
| `gen-ffi-header.sh` | Regenerate `gdx_ffi.h` from `rust/gdx_ffi` via cbindgen |

Old names (`bootstrap.sh`, `build-android.sh`, `ci-setup-godot.sh`, `gen-header.sh`,
`check-env.sh`) are forwarding shims kept for compatibility.

## Third-party

Godot 4.1.4-stable (MIT), wgpu/naga 30.0.2, raw-window-handle 0.6.2, flate2,
image/png, squish, fontdue, rustybuzz, swash, soft-aes, md5/sha2. Crate versions are
pinned exactly in `rust/Cargo.toml`. Third-party licenses are preserved; nothing is
relicensed.

## License

MIT. See [LICENSE](LICENSE).
