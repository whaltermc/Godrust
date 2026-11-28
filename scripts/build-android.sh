#!/usr/bin/env bash
# Env: ARCH=arm64|arm32|x86_64  TARGET=template_release|template_debug  EXTRA_SCONS_ARGS="..."
# RUST_BUILD=auto|skip (default: auto). If auto, builds Rust for the target arch.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="${ARCH:-arm64}"
TARGET="${TARGET:-template_release}"
EXTRA_SCONS_ARGS="${EXTRA_SCONS_ARGS:-}"
RUST_BUILD="${RUST_BUILD:-auto}"

case "$ARCH" in
  arm64)  RUST_TARGET="aarch64-linux-android"; ABI=arm64-v8a ;;
  arm32)  RUST_TARGET="armv7-linux-androideabi"; ABI=armeabi-v7a ;;
  x86_64) RUST_TARGET="x86_64-linux-android"; ABI=x86_64 ;;
  *) echo "unsupported ARCH=$ARCH"; exit 1 ;;
esac

[ -d "$ROOT/godot/.git" ] || { echo "Run ./scripts/bootstrap.sh first"; exit 1; }

# --- Rust build ---
if [ "$RUST_BUILD" != "skip" ]; then
  echo "== Rust ($RUST_TARGET) =="
  ( cd "$ROOT/rust" && cargo build --release --target "$RUST_TARGET" -p gdx_ffi )
  # Copy staticlib to where godot-module/gdx_rust SCsub expects it
  mkdir -p "$ROOT/rust/target/$RUST_TARGET/release"
  # The SCsub expects libgdx_ffi.a in target/<triple>/release/
  # Already there from cargo build
fi

# --- Godot build ---
echo "== Godot ($ARCH, $TARGET) =="
( cd "$ROOT/godot" && scons platform=android arch="$ARCH" target="$TARGET" -j"$(nproc)" $EXTRA_SCONS_ARGS )

# --- Gradle templates ---
echo "== Gradle templates =="
( cd "$ROOT/godot/platform/android/java" && ./gradlew generateGodotTemplates )

echo "Done. Templates are in godot/bin/"
