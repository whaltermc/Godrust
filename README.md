# Godrust

Android-only fork of **Godot 4.1.4-stable** with a Rust/wgpu renderer. Heavy engine internals
(PCK parsing, decoding, render loop) are rebuilt in Rust; wgpu is the only renderer. Existing
Godot games run unmodified — authoring and import stay on stock Godot 4.1.4 desktop.

## Quick start

```bash
git clone https://github.com/whaltermc/Godrust.git && cd Godrust
./scripts/setup-engine.sh      # clone Godot, apply patches, link module
./scripts/build-templates.sh   # arm64, template_release → godot/bin/*.tpz, *.aar
```

Env knobs: `ARCH=arm64|x86_64`, `TARGET=template_release|template_debug`,
`EXTRA_SCONS_ARGS=...`. Rust-only tests: `cd rust && cargo test --workspace`.

## What changes

| Stock Godot 4.1.4 | Godrust |
|---|---|
| Forward+, Mobile, GLES3, RenderingDevice renderers | wgpu (Vulkan primary) only |
| C++ render loop | Rust render loop via C ABI FFI |
| PCK/resource loading in C++ | PCK, decoding, loading in Rust |
| ShaderLanguage → GLSL in C++ | Godot shader → WGSL via naga (Rust) |
| Android export templates | arm64-v8a, x86_64 (`template_release`/`template_debug`) |

The `godot/` tree is **not committed** — every engine change lives as a reviewable patch
in `patches/`. `scripts/setup-engine.sh` clones `4.1.4-stable`, replays the patch series,
and links `godot-module/gdx_rust` into `godot/modules/`.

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