# Contributing to Godrust

Godrust is an Android-only fork of Godot 4.1.4-stable that replaces the rendering backend
with a Rust/wgpu implementation and rebuilds heavy engine internals (PCK, decoding, text,
physics, audio) in Rust.

## Prerequisites

- Rust (stable toolchain)
- Android NDK r23c
- Android SDK (API level 33)
- Java 17
- Python 3.10+
- SCons 4.x

## Building

```bash
# Bootstrap: check tools, clone Godot 4.1.4-stable, apply patches, link module
./scripts/setup-engine.sh

# Build release templates (Rust + scons + Gradle)
./scripts/build-templates.sh ARCH=arm64 TARGET=template_release

# Build debug templates
./scripts/build-templates.sh ARCH=arm64 TARGET=template_debug

# x86_64 (emulator)
./scripts/build-templates.sh ARCH=x86_64 TARGET=template_release
```

Pushes to `master` build `.tpz` + `.aar` for arm64-v8a and x86_64 in CI; releases are
published from `v*` tags.

## Development workflow

1. Fork the repository.
2. Create a feature branch: `git checkout -b feature/amazing-feature`.
3. Bootstrap: `./scripts/setup-engine.sh`.
4. Make changes — in `rust/` for Rust code, in `godot/` for engine code.
5. Run tests: `cargo test --workspace` and build:
   `./scripts/build-templates.sh ARCH=arm64 TARGET=template_debug`.
6. Export engine changes: `./scripts/export-patches.sh`.
7. Commit and push to your fork. Open a Pull Request.

> **Important:** `godot/` is never committed. `patches/` is the source of truth for every
> engine change. If your PR changes engine behavior, it must include regenerated patches.

## Code style

### Rust
- `cargo fmt --all` before committing
- `cargo clippy --workspace` must pass
- `cargo test --workspace` must pass
- Pin crate versions exactly (`=`); no wildcard dependencies
- Cross the FFI in batches — no per-object calls in hot loops, no Godot types across
  the boundary
- No panics across the FFI (release builds use `panic = "abort"`)

### C++
- Follow Godot's existing code style
- Read the 4.1.4 source before editing a subsystem
- Keep the C++ glue thin — it forwards, it does not implement

## Pull request guidelines

- Keep PRs focused on one feature or bug fix.
- Include tests; update golden/screenshot tests in `tracking/PARITY.md`.
- Update `tracking/STUBS.md` and `tracking/PROFILE.md` for stubs or performance changes.
- Update documentation as needed.
- Ensure all CI checks pass.

## License

MIT. By contributing, you agree your contributions are licensed under MIT.