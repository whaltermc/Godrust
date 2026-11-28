#!/usr/bin/env bash
# Regenerate the C ABI header (godot-module/gdx_rust/gdx_ffi.h) from the Rust
# gdx_ffi crate via cbindgen. Run this after changing any #[repr(C)] or
# extern "C" declaration in rust/gdx_ffi.
# Usage: ./scripts/gen-ffi-header.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

command -v cbindgen >/dev/null 2>&1 || {
  echo "error: cbindgen not found. Install with: cargo install cbindgen" >&2
  exit 1
}

cd "$ROOT/rust"
cbindgen --config gdx_ffi/cbindgen.toml --crate gdx_ffi \
  --output "$ROOT/godot-module/gdx_rust/gdx_ffi.h"
echo "Wrote godot-module/gdx_rust/gdx_ffi.h"
