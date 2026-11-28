# godot-rust-android

Android-only fork of **Godot 4.1.4-stable** where the slow/heavy engine parts are rebuilt in Rust
and **wgpu is the only renderer** (Forward+, Mobile, Compatibility and RenderingDevice drivers are removed).
Game shaders are converted to WGSL automatically at load time.

This repo does NOT contain Godot. `scripts/bootstrap.sh` clones the `4.1.4-stable` tag into `./godot`,
creates the `rust-android` branch and links `godot-module/gdx_rust` into `godot/modules/`.

## Quick start

    ./scripts/bootstrap.sh          # check tools, clone Godot 4.1.4-stable, link the module
    ./scripts/build-android.sh      # cargo-ndk build + scons + gradle export templates

Then point your coding agent at the project:

> Read AGENTS.md, docs/PROMPT.md and docs/phases/00-profile-and-baseline.md. Start Phase 0.

## Layout

    AGENTS.md                 rules for coding agents (CLAUDE.md points to it)
    docs/PROMPT.md            the full master prompt (paste-able on its own)
    docs/ARCHITECTURE.md      C++/Rust split, ownership, threading
    docs/ANDROID.md           Android-specific constraints and build notes
    docs/FFI.md               C ABI rules
    docs/phases/              one checklist per phase (00-06)
    tracking/                 PROFILE.md, STUBS.md, PARITY.md (agents keep these current)
    rust/                     Cargo workspace (gdx_* crates, gdx_ffi builds the staticlib)
    godot-module/gdx_rust/    Godot SCons module that links the Rust staticlib
    patches/                  exported patches (git format-patch) against 4.1.4-stable
    scripts/                  bootstrap, build, header generation
    godot/                    (created by bootstrap) the Godot fork

## Workflow notes

- Authoring and import stay on stock Godot 4.1.4 desktop. Only the Android export templates are forked.
- Build only template targets (`template_release` / `template_debug`). The editor is not built or shipped.
- After each phase run `git -C godot format-patch 4.1.4-stable -o ../patches/` so changes are reviewable.
