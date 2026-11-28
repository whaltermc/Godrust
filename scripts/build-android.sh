#!/usr/bin/env bash
# Env: ARCH=arm64|arm32|x86_64  TARGET=template_release|template_debug  EXTRA_SCONS_ARGS="..."
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARCH="${ARCH:-arm64}"
TARGET="${TARGET:-template_release}"
EXTRA_SCONS_ARGS="${EXTRA_SCONS_ARGS:-}"

case "$ARCH" in
  arm64)  ABI=arm64-v8a ;;
  arm32)  ABI=armeabi-v7a ;;
  x86_64) ABI=x86_64 ;;
  *) echo "unsupported ARCH=$ARCH"; exit 1 ;;
esac

[ -d "$ROOT/godot/.git" ] || { echo "Run ./scripts/bootstrap.sh first"; exit 1; }

echo "== Rust ($ABI) =="
( cd "$ROOT/rust" && cargo ndk -t "$ABI" build --release -p gdx_ffi )

echo "== Godot ($ARCH, $TARGET) =="
( cd "$ROOT/godot" && scons platform=android arch="$ARCH" target="$TARGET" -j"$(nproc)" $EXTRA_SCONS_ARGS )

echo "== Gradle templates =="
( cd "$ROOT/godot/platform/android/java" && ./gradlew generateGodotTemplates )

echo "Done. Templates are in godot/bin/"
