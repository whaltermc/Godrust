#!/usr/bin/env bash
# Verify the hand-maintained FFI header (godot/drivers/wgpu_rd/gdx_rd_ffi.h)
# is in place and mentions the sentinel constants shared with the Rust crate.
# The header is NOT generated: update it by hand whenever a #[repr(C)] POD in
# rust/gdx_ffi/src/consts.rs changes, keeping both sides in sync.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HEADER="$ROOT/godot/drivers/wgpu_rd/gdx_rd_ffi.h"

[ -f "$HEADER" ] || { echo "ERROR: $HEADER missing." >&2; exit 1; }

for sentinel in \
  GDX_RD_UNIFORM_TYPE_SAMPLER_WITH_TEXTURE \
  GDX_RD_FORMAT_ID_SAME \
  GDX_RD_SAMPLER_BINDING_OFFSET \
  GdxRdRenderPipelineDesc \
  GdxRdDrawListParams; do
  grep -q "$sentinel" "$HEADER" || {
    echo "ERROR: $HEADER is missing sentinel '$sentinel' — header and rust/gdx_ffi/src/consts.rs are out of sync." >&2
    exit 1
  }
done

for sentinel in \
  "pub struct FfiRenderPipelineDesc" \
  "pub struct FfiDrawListParams" \
  "SAMPLER_BINDING_OFFSET"; do
  grep -rq "$sentinel" "$ROOT/rust/gdx_ffi/src/" || {
    echo "ERROR: rust/gdx_ffi is missing sentinel '$sentinel'." >&2
    exit 1
  }
done

echo "FFI header OK: $HEADER (hand-maintained, mirrors rust/gdx_ffi/src/consts.rs)"
