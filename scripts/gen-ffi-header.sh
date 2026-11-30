#!/usr/bin/env bash
# Regenerate the C ABI header (gdx_ffi.h) from the Rust gdx_ffi crate via
# cbindgen. Run this after changing any #[repr(C)] or extern "C" declaration
# in rust/gdx_ffi.
# Usage: ./scripts/gen-ffi-header.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# The gdx_rust module lives in the vendored engine tree; fall back to the old
# godot-module/ location for checkouts that predate the layout migration.
if [ -d "$ROOT/godot/modules/gdx_rust" ]; then
  MODULE_DIR="$ROOT/godot/modules/gdx_rust"
elif [ -d "$ROOT/godot-module/gdx_rust" ]; then
  MODULE_DIR="$ROOT/godot-module/gdx_rust"
else
  echo "ERROR: gdx_rust module not found (expected godot/modules/gdx_rust)." >&2
  exit 1
fi

command -v cbindgen >/dev/null 2>&1 || {
  echo "error: cbindgen not found. Install with: cargo install cbindgen" >&2
  exit 1
}

cd "$ROOT/rust"
cbindgen --config gdx_ffi/cbindgen.toml --crate gdx_ffi \
  --output "$MODULE_DIR/gdx_ffi.h"
echo "Wrote $MODULE_DIR/gdx_ffi.h"
