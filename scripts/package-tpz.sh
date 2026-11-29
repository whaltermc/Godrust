#!/usr/bin/env bash
# Package Godrust Android export templates into a .tpz bundle.
#
# A .tpz is a zip with a single top-level `templates/` directory. Godot's
# template manager ("Install from file") unpacks it into the templates dir.
# Android exports need: android_source.zip (gradle build method) plus the
# prebuilt APKs; the AAR is shipped alongside for library embedding.
#
# Env:
#   ARCH   arm64|x86_64            (default arm64)
#   TARGET template_release|template_debug  (default template_release)
#
# Usage: ./scripts/package-tpz.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_BIN="$ROOT/godot/bin"
ARCH="${ARCH:-arm64}"
TARGET="${TARGET:-template_release}"

usage() {
  echo "Usage: [ARCH=arm64|x86_64] [TARGET=template_release|template_debug] $0"
  exit 0
}
case "${1:-}" in -h|--help) usage ;; esac

[ -d "$GODOT_BIN" ] || { echo "ERROR: $GODOT_BIN not found — build templates first."; exit 1; }

STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/templates"

# Files the Godot editor expects inside a template bundle.
COPIED=0
for f in android_source.zip android_debug.apk android_release.apk; do
  if [ -f "$GODOT_BIN/$f" ]; then
    cp "$GODOT_BIN/$f" "$STAGE/templates/$f"
    COPIED=$((COPIED + 1))
  fi
done
if [ "$COPIED" -eq 0 ]; then
  echo "ERROR: no template artifacts (android_source.zip / *.apk) in $GODOT_BIN"
  exit 1
fi

OUT="$GODOT_BIN/godrust-android-templates-$ARCH-$TARGET.tpz"
rm -f "$OUT"
( cd "$STAGE" && zip -q -r "$OUT" templates )
echo "Packaged $OUT:"
unzip -l "$OUT"
