#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/rust"
cbindgen --config gdx_ffi/cbindgen.toml --crate gdx_ffi \
  --output "$ROOT/godot-module/gdx_rust/gdx_ffi.h"
echo "Wrote godot-module/gdx_rust/gdx_ffi.h"
