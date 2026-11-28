# Contributing to Godrust

Thank you for your interest in contributing to **Godrust**! Godrust is an Android-only fork of
Godot 4.1.4 that replaces the rendering backend with a Rust/wgpu implementation and rebuilds the
heavy engine internals (PCK, decoding, text, physics, audio) in Rust.

## Getting started

### Prerequisites

- Rust (stable toolchain)
- Android NDK r23c
- Android SDK (API level 33)
- Java 17
- Python 3.10+
- SCons 4.x

### Building

```bash
# Bootstrap: check tools, clone Godot 4.1.4-stable, apply patches, link the gdx_rust module
./scripts/setup-engine.sh

# Build release templates (Rust + scons + Gradle)
./scripts/build-templates.sh ARCH=arm64 TARGET=template_release

# Build debug templates
./scripts/build-templates.sh ARCH=arm64 TARGET=template_debug
```

Pushes to `master` build the Android export templates (`.tpz` + `.aar`) for arm64 and arm32 in CI;
releases are published from `v*` tags.

## Development workflow

1. Fork the repository.
2. Create a feature branch: `git checkout -b feature/amazing-feature`.
3. Bootstrap the engine tree if you haven't: `./scripts/setup-engine.sh`.
4. Make your changes — in `rust/` for Rust code, in `godot/` for engine code.
5. Run tests: `cargo test --workspace` and build: `./scripts/build-templates.sh ARCH=arm64 TARGET=template_debug`.
6. Export engine changes to the patch series: `./scripts/export-patches.sh`.
7. Commit your changes: `git commit -m 'Add amazing feature'`.
8. Push to your fork: `git push origin feature/amazing-feature`.
9. Open a Pull Request.

> **Important:** the `godot/` directory is never committed. The `patches/` directory is the source
> of truth for every engine change. If your PR changes engine behavior, it must include the
> regenerated patches.

## Code style

### Rust

- Follow standard Rust style: `cargo fmt --all`
- Lint before committing: `cargo clippy --workspace`
- All tests must pass: `cargo test --workspace`
- Pin crate versions exactly (`=`); no wildcard dependencies
- Cross the FFI in batches — no per-object calls in hot loops, no Godot types across the boundary
- No panics across the FFI (release builds use `panic = "abort"`)

### C++

- Follow Godot's existing code style
- Read the 4.1.4 source before editing a subsystem; do not invent Godot internals
- Keep the C++ glue behind the `gdx_rust` module thin — it forwards, it does not implement

### Python

- Follow PEP 8
- Use type hints where possible

## Pull request guidelines

- Keep PRs focused on a single feature or bug fix.
- Include tests for new functionality; update golden/screenshot tests in `tracking/PARITY.md`.
- Update `tracking/STUBS.md` and `tracking/PROFILE.md` when you stub something or land a
  performance-relevant change (benchmarks on a real device).
- Update documentation as needed.
- Ensure all CI checks pass.

## Reporting issues

When reporting issues, please include:

- Godrust version/commit hash
- Android device/OS version and GPU
- Steps to reproduce
- Expected vs actual behavior
- Relevant logs (`adb logcat`) or screenshots

## Code of conduct

This project follows the
[Contributor Covenant Code of Conduct](https://www.contributor-covenant.org/version/2/1/code_of_conduct/).
By participating, you are expected to uphold this code.

## License

By contributing to Godrust, you agree that your contributions will be licensed under the
[MIT License](LICENSE). Third-party components keep their own licenses — see
[README.md](README.md#third-party-components) for the full list and credits.
