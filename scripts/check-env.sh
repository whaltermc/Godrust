#!/usr/bin/env bash
set -euo pipefail
missing=0
need() { command -v "$1" >/dev/null 2>&1 || { echo "missing: $1"; missing=1; }; }
for t in git python3 scons cargo rustup java; do need "$t"; done
command -v cargo-ndk >/dev/null 2>&1 || { echo "missing: cargo-ndk (cargo install cargo-ndk)"; missing=1; }
command -v cbindgen >/dev/null 2>&1 || { echo "missing: cbindgen (cargo install cbindgen)"; missing=1; }
[ -n "${ANDROID_HOME:-}" ] || { echo "missing: ANDROID_HOME"; missing=1; }
[ -n "${ANDROID_NDK_ROOT:-}" ] || { echo "missing: ANDROID_NDK_ROOT (use the NDK version pinned in godot/platform/android/java/build.gradle)"; missing=1; }
exit $missing
