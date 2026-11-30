#!/usr/bin/env bash
# Prepare the vendored Godot 4.1.4 engine (godot/) for building.
#
# The engine is committed in this repository (patched directly, no clone/replay):
#  - migrates godot-module/gdx_rust into godot/modules/gdx_rust if it still
#    lives in the old location (one-time layout migration)
#  - verifies the tree layout and toolchain targets
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_DIR="$ROOT/godot"

if [ ! -f "$GODOT_DIR/version.py" ]; then
  echo "ERROR: $GODOT_DIR does not contain the vendored Godot source."
  echo "The engine is committed in this repository — git pull / git checkout if it is missing."
  exit 1
fi

# --- One-time migration from the old godot-module/ + symlink layout ---
if [ -L "$GODOT_DIR/modules/gdx_rust" ]; then
  if [ -d "$ROOT/godot-module/gdx_rust" ]; then
    echo "== Replacing modules/gdx_rust symlink with the real module directory =="
    rm "$GODOT_DIR/modules/gdx_rust"
    mv "$ROOT/godot-module/gdx_rust" "$GODOT_DIR/modules/gdx_rust"
    rmdir "$ROOT/godot-module" 2>/dev/null || true
  else
    echo "ERROR: modules/gdx_rust is a dangling symlink and godot-module/gdx_rust is gone." >&2
    echo "Restore the module (git checkout -- godot/modules/gdx_rust) or fix the layout." >&2
    exit 1
  fi
elif [ -d "$ROOT/godot-module/gdx_rust" ] && [ ! -e "$GODOT_DIR/modules/gdx_rust" ]; then
  echo "== Moving godot-module/gdx_rust into godot/modules/ =="
  mv "$ROOT/godot-module/gdx_rust" "$GODOT_DIR/modules/gdx_rust"
  rmdir "$ROOT/godot-module" 2>/dev/null || true
fi

if [ ! -f "$GODOT_DIR/modules/gdx_rust/SCsub" ]; then
  echo "ERROR: godot/modules/gdx_rust is missing (expected the gdx_rust module there)."
  exit 1
fi

chmod +x "$GODOT_DIR/platform/android/java/gradlew" 2>/dev/null || true
rustup target add aarch64-linux-android x86_64-linux-android || true

echo "Vendored Godot 4.1.4 engine ready in $GODOT_DIR (module: godot/modules/gdx_rust)."
echo "Next: ./scripts/build-templates.sh"
