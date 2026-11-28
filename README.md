# Godrust

[![Build Android Templates](https://github.com/whaltermc/Godrust/actions/workflows/build-android.yml/badge.svg)](https://github.com/whaltermc/Godrust/actions/workflows/build-android.yml)
[![Release](https://img.shields.io/github/v/release/whaltermc/Godrust?label=release)](https://github.com/whaltermc/Godrust/releases)
[![Rolling build](https://img.shields.io/badge/rolling-latest-orange)](https://github.com/whaltermc/Godrust/releases/tag/latest)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Android%20arm64%20%C2%B7%20arm32-green)](#quick-start)
[![Godot](https://img.shields.io/badge/base-Godot%204.1.4--stable-blueviolet)](https://github.com/godotengine/godot/releases/tag/4.1.4-stable)
[![Renderer](https://img.shields.io/badge/renderer-wgpu%20(Vulkan)-orange)](docs/ARCHITECTURE.md)

**Godrust** is an Android-only fork of **Godot 4.1.4-stable** where the heavy engine internals are
rebuilt in Rust and **wgpu is the only renderer**. Godot's Forward+, Mobile, Compatibility (GLES3)
and RenderingDevice (Vulkan/D3D12/Metal) drivers are removed. Game shaders are converted to WGSL
automatically at load time. Existing Godot games run unmodified.

This repository does **not** contain the Godot sources. `scripts/setup-engine.sh` clones the
`4.1.4-stable` tag into `./godot`, creates the `rust-android` branch and links
`godot-module/gdx_rust` into `godot/modules/`. Every engine change lives as a reviewable patch in
`patches/`.

---

## 🧭 Shortcuts

Everything a developer needs is reachable from here — no need to explore the tree.

| | | | |
|:---:|:---:|:---:|:---:|
| [![How it works](https://img.shields.io/badge/read-How%20it%20works-8A2BE2)](#how-the-engine-works) | [![Quick start](https://img.shields.io/badge/run-Quick%20start-success)](#quick-start) | [![Scripts](https://img.shields.io/badge/run-Scripts%20reference-yellow)](#scripts-reference) | [![CI](https://img.shields.io/badge/ci-Actions%20runs-blue)](https://github.com/whaltermc/Godrust/actions) |
| [![Releases](https://img.shields.io/badge/dl-Releases%20(.tpz/.aar)-red)](https://github.com/whaltermc/Godrust/releases) | [![Architecture](https://img.shields.io/badge/doc-Architecture-critical)](docs/ARCHITECTURE.md) | [![Android](https://img.shields.io/badge/doc-Android%20notes-important)](docs/ANDROID.md) | [![FFI](https://img.shields.io/badge/doc-FFI%20rules-informational)](docs/FFI.md) |
| [![Contributing](https://img.shields.io/badge/join-Contributing-brightgreen)](CONTRIBUTING.md) | [![Third-party](https://img.shields.io/badge/legal-Third--party%20components-lightgrey)](#third-party-components) | [![Credits](https://img.shields.io/badge/♥-Credits-ff69b4)](#credits) | [![License](https://img.shields.io/badge/legal-MIT%20License-blue)](LICENSE) |

**Tracking** (kept current by CI and contributors):
[PROFILE.md](tracking/PROFILE.md) — benchmarks ·
[PARITY.md](tracking/PARITY.md) — golden/screenshot tests ·
[STUBS.md](tracking/STUBS.md) — every stub with its TODO ·
[Phase checklists](docs/phases/) (00–06)

<details>
<summary>Full table of contents</summary>

- [How the engine works](#how-the-engine-works)
- [Quick start](#quick-start)
- [Scripts reference](#scripts-reference)
- [CI: artifacts & releases](#ci-artifacts--releases)
- [Layout](#layout)
- [Workflow notes](#workflow-notes)
- [Third-party components](#third-party-components)
- [Credits](#credits)
- [License](#license)

</details>

---

## How the engine works

Godrust keeps the parts of Godot that games depend on and replaces the parts that are slow or
platform-bound:

| Kept in C++ (Godot 4.1.4)                           | Rebuilt in Rust (`rust/`)                               |
|-----------------------------------------------------|---------------------------------------------------------|
| Scene tree, GDScript, signals                       | `RenderingServer` implementation (wgpu renderer)        |
| Resource/import format knowledge (`.res`, `.tscn`)  | PCK parsing, indexing, encryption                       |
| ShaderLanguage parser (`.gdshader`)                 | Texture, audio and font decoding                        |
| Android platform layer (Java/JNI, input, lifecycle) | Text shaping, physics hot paths, audio mixing           |
| DisplayServer / window / surface ownership          | Swapchain, pipelines, GPU memory, render graph          |

### The custom engine pipeline

```
        stock Godot 4.1.4 editor (desktop)                Android device / emulator
        ───────────────────────────────                   ───────────────────────────
        author scene, import assets,                        ┌──────────────────────┐
        export project to .pck                              │  Godrust runtime     │
                 │                                          │  ──────────────────  │
                 └──────── .pck + export presets ──────────►│  C++ Godot core      │
                                        (unmodified)        │   ├─ SceneTree/GDScript
                                                            │   ├─ DisplayServer   │
                                                            │   │    ANativeWindow │
                                                            │   └─ gdx_rust module │
                                                            │        │ C ABI (FFI) │
                                                            │   ┌────▼──────────┐   │
                                                            │   │ Rust: gdx_ffi │   │
                                                            │   │ gdx_pck/gdx_io│   │
                                                            │   │ gdx_shader    │   │
                                                            │   │ gdx_gpu ──────┼───┼──► wgpu ──► Vulkan
                                                            │   └───────────────┘   │            (GLES via wgpu)
                                                            └──────────────────────┘
```

1. **Authoring stays on stock Godot.** Games are built and imported in the untouched Godot 4.1.4
   desktop editor. Godrust only forks the **Android export templates**, so any project exported by
   stock Godot loads in Godrust without changes.

2. **Bootstrapping.** `scripts/ci-setup-engine.sh` clones the upstream `4.1.4-stable` tag, replays
   the patch series in `patches/` on top of it and symlinks the `gdx_rust` module in. The result is
   a Godot tree that no longer compiles any stock renderer driver and links a Rust staticlib
   instead.

3. **Rendering.** The C++ glue module registers `RenderingServerWgpu`, a drop-in implementation of
   Godot's `RenderingServer` interface. Every virtual call is recorded into a batched command
   buffer of plain-old-data and submitted **once per frame/viewport** over the FFI — never
   per-object. On the Rust side, `gdx_gpu` builds a render graph, culls, draws via **wgpu** and
   presents. wgpu talks to Vulkan directly; GLES compatibility comes from wgpu itself, not from
   Godot.

4. **Shaders.** Godot's ShaderLanguage parser in C++ still parses `.gdshader` files. `gdx_shader`
   takes the parsed AST, lowers it through **naga** to **WGSL**, caches the result by content hash
   (in memory and on disk), and hands the WGSL to wgpu. Nothing about the game's shader authoring
   changes.

5. **Resources.** PCK files are parsed, indexed and decrypted in Rust (`gdx_pck`); file reads are
   served through Godot's `FileAccess` hooks so resource paths work exactly as in stock Godot.
   Textures, audio and fonts are decoded in Rust (`gdx_io`) — including ETC2/ASTC-native handling
   and a CPU fallback for BC formats.

6. **Ownership and safety.** Rust owns all GPU resources and decoded data, keyed by the same RIDs
   Godot uses. C++ only holds opaque handles and short-lived views. No Godot types cross the FFI:
   only `#[repr(C)]` PODs, opaque handles and byte buffers (see `docs/FFI.md`). Release builds use
   `lto = "fat"`, `codegen-units = 1`, `panic = "abort"` and a panic hook that logs through Godot's
   error channel and aborts — no unwinding across the C boundary.

7. **Android runtime.** The stock Android `DisplayServer` passes the `ANativeWindow` to Rust via
   `raw-window-handle`. Surface loss on pause/resume, rotation and resize is handled in Rust by
   destroying and rebuilding the wgpu surface and swapchain. Vulkan is the primary backend.

---

## Quick start

```bash
git clone https://github.com/whaltermc/Godrust.git && cd Godrust

./scripts/setup-engine.sh                       # doctor + clone Godot 4.1.4 + patches + link module
./scripts/build-templates.sh                    # arm64, template_release → godot/bin/*.tpz, *.aar
```

Environment knobs: `ARCH=arm64|arm32|x86_64`, `TARGET=template_release|template_debug`,
`EXTRA_SCONS_ARGS=...`. Rust-only tests: `cd rust && cargo test --workspace`.
Check your toolchain any time with `./scripts/doctor.sh`.

## Scripts reference

All scripts live in `scripts/`, are `set -euo pipefail` bash, and print help with `--help`.

| Script | Purpose |
|--------|---------|
| `setup-engine.sh` | **One-time setup.** Runs `doctor.sh`, clones Godot `4.1.4-stable` into `godot/`, creates the `rust-android` branch, links `godot-module/gdx_rust` into `godot/modules/`. Safe to re-run. |
| `doctor.sh` | **Environment check.** Verifies required tools (git, python3, scons, cargo, cargo-ndk, cbindgen, java 17), `ANDROID_HOME` and `ANDROID_NDK_ROOT`. Exit 0 = ready to build. |
| `build-templates.sh` | **The main build.** Rust (`cargo build` for the target triple) → Godot (`scons platform=android`) → Gradle (`generateGodotTemplates`). Output lands in `godot/bin/` (`.tpz`, `.aar`, `.apk`). Knobs: `ARCH`, `TARGET`, `EXTRA_SCONS_ARGS`, `RUST_BUILD=auto\|skip`. |
| `ci-setup-engine.sh` | **CI engine setup.** Fresh clone of the `4.1.4-stable` tag + replay of the full `patches/` series + module symlink. Used by the GitHub workflow; idempotent (`git reset --hard` + `git clean` first). |
| `export-patches.sh` | **Patch export.** Diffs the local `godot/` tree against the recorded base commit and writes one patch file per changed path into `patches/`. Run after every engine change. |
| `gen-ffi-header.sh` | **FFI header gen.** Regenerates `godot-module/gdx_rust/gdx_ffi.h` from `rust/gdx_ffi` via cbindgen. Run after changing any `#[repr(C)]` or `extern "C"` declaration. |

<details>
<summary>Legacy aliases (kept for older docs)</summary>

`bootstrap.sh`, `build-android.sh`, `check-env.sh`, `ci-setup-godot.sh` and `gen-header.sh` are
thin wrappers that forward to the scripts above. Prefer the new names.

</details>

## CI: artifacts & releases

Every push to `master` and every manual run builds the Android export templates for
**arm64-v8a** and **armeabi-v7a** (`template_release`) and:

1. uploads the `.tpz` + `.aar` artifacts to the workflow run, and
2. **publishes them to GitHub Releases**:
   - every `v*` tag → a versioned release (`Godrust Android Templates v…`) with release notes;
   - every master build → the rolling [`latest`](https://github.com/whaltermc/Godrust/releases/tag/latest)
     pre-release, whose assets are overwritten each build.

| File | Purpose |
|------|---------|
| `*.tpz` | Export template bundle — install via Godot's template manager |
| `*.aar` | Prebuilt Android library (`org.godotengine:godot-rust`) |

## Layout

```
README.md                  this file
CONTRIBUTING.md            how to build and send changes
LICENSE                    MIT license + third-party notices
AGENTS.md                  rules for coding agents (CLAUDE.md points to it)
docs/PROMPT.md             the full master prompt (paste-able on its own)
docs/ARCHITECTURE.md       C++/Rust split, ownership, threading
docs/ANDROID.md            Android-specific constraints and build notes
docs/FFI.md                C ABI rules
docs/phases/               one checklist per phase (00-06)
tracking/                  PROFILE.md, STUBS.md, PARITY.md (agents keep these current)
rust/                      Cargo workspace (gdx_* crates, gdx_ffi builds the staticlib)
godot-module/gdx_rust/     Godot SCons module: RenderingServerWgpu + FFI glue
patches/                   exported patches against 4.1.4-stable (source of truth for the fork)
scripts/                   setup, build, doctor, CI setup, patch export, header gen
godot/                     (created by setup) the patched Godot tree — not committed
.github/workflows/         Android template build (AAR + TPZ) + release publishing
```

## Workflow notes

- Authoring and import stay on stock Godot 4.1.4 desktop. Only the Android export templates are forked.
- Build only template targets (`template_release` / `template_debug`). The editor is not built or shipped.
- Engine changes are exported to `patches/` (`./scripts/export-patches.sh`); the `godot/` tree itself is never committed.

---

## Third-party components

Godrust is built on the work of many projects. All third-party code is used unmodified through
standard dependency channels (upstream tags, crates.io, Maven).

### Engine base

| Component      | Version      | License | Role                                              |
|----------------|--------------|---------|---------------------------------------------------|
| [Godot Engine](https://github.com/godotengine/godot) | 4.1.4-stable | MIT     | Base engine: scene tree, GDScript, platform layer |

### Rust crates (pinned in `rust/Cargo.toml`)

| Crate                     | Version | Role                                             |
|---------------------------|---------|--------------------------------------------------|
| [`wgpu`](https://crates.io/crates/wgpu)             | 30.0.2  | Graphics backend (Vulkan primary, GLES fallback)  |
| [`naga`](https://crates.io/crates/naga)             | 30.0.2  | Shader translation: Godot shaders → WGSL          |
| [`raw-window-handle`](https://crates.io/crates/raw-window-handle) | 0.6.2   | ANativeWindow → wgpu surface bridging             |
| [`futures`](https://crates.io/crates/futures)       | 0.3.34  | Async GPU work on the Rust render thread          |
| [`flate2`](https://crates.io/crates/flate2)         | 1.1.11  | zlib/DEFLATE for PCK and compressed resources     |
| [`image`](https://crates.io/crates/image) / [`png`](https://crates.io/crates/png) | 0.25.10 / 0.18.1 | Texture decoding (PNG et al.)            |
| [`squish`](https://crates.io/crates/squish)         | 2.0.0-beta1 | CPU block compression fallback for BC formats |
| [`fontdue`](https://crates.io/crates/fontdue)       | 0.9.0   | Font rasterization                               |
| [`rustybuzz`](https://crates.io/crates/rustybuzz)   | 0.20.1  | Unicode text shaping                             |
| [`swash`](https://crates.io/crates/swash)           | 0.2.10  | Font scale/cache                                 |
| [`soft-aes`](https://crates.io/crates/soft-aes)     | 0.2.2   | AES for encrypted PCK (no OS keystore dependency) |
| [`md5`](https://crates.io/crates/md5) / [`sha2`](https://crates.io/crates/sha2) | 0.8.1 / 0.10.8 | Checksums and shader cache keys |

Crates are pulled from crates.io with exact versions (`=`) pinned for reproducibility. Their
licenses are recorded in each crate's `Cargo.toml` (predominantly MIT OR Apache-2.0); run
`cargo license` inside `rust/` for a complete report.

### Android toolchain

| Component | Version | Role                                   |
|-----------|---------|----------------------------------------|
| Android NDK | r23c    | C++ cross-compilation for the engine  |
| Android SDK | API 33  | Platform, build-tools 33/34           |
| Gradle / AGP | 7.6 / 7.4.2 | Android template packaging       |
| Kotlin      | 1.8.22  | Godot's Android Java/Kotlin glue      |
| JDK         | 17      | Gradle toolchain                      |

## Credits

- **Godot Engine** — © Juan Linietsky, Ariel Manzur, Rémi Verschelde and the
  [Godot Engine contributors](https://github.com/godotengine/godot/blob/master/COPYRIGHT.txt).
  Godrust is a fork of Godot 4.1.4-stable and would not exist without their work.
- **gfx-rs project** — [`wgpu`](https://github.com/gfx-rs/wgpu) and
  [`naga`](https://github.com/gfx-rs/naga), the foundation of the Godrust renderer.
- **yeslogic / RazrFalcon** — [`rustybuzz`](https://github.com/RazrFalcon/rustybuzz),
  [`swash`](https://github.com/dfrg/swash) and [`fontdue`](https://github.com/mooman219/fontdue)
  for text rendering.
- **RustCrypto** — [`sha2`](https://github.com/RustCrypto/hashes) and [`md5`](https://github.com/RustCrypto/hashes).
- **The Godot Android platform maintainers** — the Gradle template build machinery in
  `platform/android/java` is upstream Godot work, adapted here for a Rust-rendered engine.
- All Rust crate authors — see `rust/Cargo.lock` for the full dependency graph.

## License

Godrust is MIT licensed — see [LICENSE](LICENSE). The bundled third-party components keep their
own licenses (MIT, Apache-2.0, dual MIT/Apache-2.0, BSD, zlib as applicable); nothing here
relicenses them. Godot Engine's license text and copyright are preserved in the cloned
`godot/` tree and in every exported patch.
