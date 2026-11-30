#!/usr/bin/env bash
# Build the Godrust Android export templates (Rust + Godot + Gradle).
#
# Env: ARCH=arm64|x86_64  TARGET=template_release|template_debug  EXTRA_SCONS_ARGS="..."
# RUST_BUILD=auto|skip (default: auto). If auto, builds Rust for the target arch.
#
# Usage: ./scripts/build-templates.sh                     # arm64, template_release
#        ARCH=x86_64 TARGET=template_debug ./scripts/build-templates.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="${ARCH:-arm64}"
TARGET="${TARGET:-template_release}"
EXTRA_SCONS_ARGS="${EXTRA_SCONS_ARGS:-}"
RUST_BUILD="${RUST_BUILD:-auto}"

usage() {
  echo "Usage: [ARCH=arm64|x86_64] [TARGET=template_release|template_debug] \\"
  echo "       [EXTRA_SCONS_ARGS=\"...\"] [RUST_BUILD=auto|skip] $0"
  exit 0
}
case "${1:-}" in -h|--help) usage ;; esac

case "$ARCH" in
  arm64)  RUST_TARGET="aarch64-linux-android"; ABI=arm64-v8a ;;
  x86_64) RUST_TARGET="x86_64-linux-android"; ABI=x86_64 ;;
  *) echo "unsupported ARCH=$ARCH"; exit 1 ;;
esac

[ -f "$ROOT/godot/version.py" ] || { echo "Vendored engine missing at godot/ — run ./scripts/setup-engine.sh"; exit 1; }
[ -f "$ROOT/godot/modules/gdx_rust/SCsub" ] || { echo "gdx_rust module missing at godot/modules/gdx_rust — run ./scripts/setup-engine.sh"; exit 1; }

# Use Java 17 for Gradle 7.6 compatibility
export JAVA_HOME="/data/data/com.termux/files/usr/lib/jvm/java-17-openjdk"
export PATH="$JAVA_HOME/bin:$PATH"

# --- Rust build ---
if [ "$RUST_BUILD" != "skip" ]; then
  echo "== Rust ($RUST_TARGET) =="
  ( cd "$ROOT/rust" && cargo build --release --target "$RUST_TARGET" -p gdx_ffi )
  mkdir -p "$ROOT/rust/target/$RUST_TARGET/release"
fi

# --- Godot build ---
echo "== Godot ($ARCH, $TARGET) =="
# vulkan=no/opengl3=no: the stock C++ renderers replaced by the Rust/wgpu
# renderer (RenderingDevice+Forward+/Mobile, GLES3) are not compiled into the
# template at all — wgpu (Rust) is the only renderer.
( cd "$ROOT/godot" && scons platform=android arch="$ARCH" target="$TARGET" vulkan=no opengl3=no -j"$(nproc)" $EXTRA_SCONS_ARGS )

# --- Gradle templates ---
echo "== Gradle templates =="
( cd "$ROOT/godot/platform/android/java" && JAVA_HOME="/data/data/com.termux/files/usr/lib/jvm/java-17-openjdk" ./gradlew generateGodotTemplates --no-daemon )

# --- Package .tpz bundle ---
echo "== Package TPZ =="
ARCH="$ARCH" TARGET="$TARGET" "$ROOT/scripts/package-tpz.sh"

echo "Done. Templates are in godot/bin/"
