#!/usr/bin/env bash
# Prepare the vendored Godot 4.1.4 engine (godot/) for building.
#
# The engine is committed in this repository (patched directly, no clone/replay):
#  - verifies the tree layout (wgpu RenderingDevice driver present)
#  - verifies the Rust toolchain targets for Android
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.."; pwd)"
GODOT_DIR="$ROOT/godot"

if [ ! -f "$GODOT_DIR/version.py" ]; then
  echo "ERROR: $GODOT_DIR does not contain the vendored Godot source."
  echo "The engine is committed in this repository — git pull / git checkout if it is missing."
  exit 1
fi

for f in \
  "$GODOT_DIR/drivers/wgpu_rd/SCsub" \
  "$GODOT_DIR/drivers/wgpu_rd/rendering_device_wgpu.cpp" \
  "$GODOT_DIR/drivers/wgpu_rd/gdx_rd_ffi.h"; do
  [ -f "$f" ] || { echo "ERROR: $f is missing (expected the wgpu RenderingDevice driver there)." >&2; exit 1; }
done

chmod +x "$GODOT_DIR/platform/android/java/gradlew" 2>/dev/null || true
rustup target add aarch64-linux-android x86_64-linux-android || true

echo "Vendored Godot 4.1.4 engine ready in $GODOT_DIR (wgpu RD driver: godot/drivers/wgpu_rd)."
echo "Next: ./scripts/build-templates.sh"
