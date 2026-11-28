# Contributing to Godot-Rust Android

Thank you for your interest in contributing to Godot-Rust Android! This is a fork of Godot 4.1.4 that replaces the rendering backend with a Rust-based wgpu implementation.

## Getting Started

### Prerequisites

- Rust (stable toolchain)
- Android NDK r23c
- Android SDK (API level 33)
- Java 17
- Python 3.10+
- SCons

### Building

```bash
# Run the bootstrap script to set up the Godot submodule and Rust toolchains
./scripts/bootstrap.sh

# Build debug template
./scripts/build-android.sh ARCH=arm64 TARGET=template_debug

# Build release template
./scripts/build-android.sh ARCH=arm64 TARGET=template_release
```

## Development Workflow

1. Fork the repository
2. Create a feature branch (`git checkout -b feature/amazing-feature`)
3. Make your changes
4. Run tests: `cargo test --workspace` and `./scripts/build-android.sh ARCH=arm64 TARGET=template_debug`
3. Commit your changes (`git commit -m 'Add amazing feature'`)
4. Push to your fork (`git push origin feature/amazing-feature`)
5. Open a Pull Request

## Code Style

### Rust
- Follow standard Rust style (`cargo fmt --all`)
- Run clippy before committing: `cargo clippy --workspace`
- All tests must pass: `cargo test --workspace`

### C++
- Follow Godot's existing code style
- Use `clang-format` if available

### Python
- Follow PEP 8
- Use type hints where possible

## Pull Request Guidelines

- Keep PRs focused on a single feature or bug fix
- Include tests for new functionality
- Update documentation as needed
- Ensure all CI checks pass

## Reporting Issues

When reporting issues, please include:
- Godot-Rust version/commit hash
- Android device/OS version
- Steps to reproduce
- Expected vs actual behavior
- Relevant logs/screenshots

## Code of Conduct

This project follows the [Contributor Covenant Code of Conduct](https://www.contributor-covenant.org/version/2/1/code_of_conduct/). By participating, you are expected to uphold this code.

## License

This project is licensed under the MIT License - see the [LICENSE](LICENSE) file for details.