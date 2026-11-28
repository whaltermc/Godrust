#!/usr/bin/env bash
# Check the build environment: required tools, Android SDK/NDK, JDK 17.
# Usage: ./scripts/doctor.sh   (exit code 0 = ready, 1 = something missing)
set -euo pipefail
missing=0

need() { command -v "$1" >/dev/null 2>&1 || { echo "missing: $1"; missing=1; }; }

echo "== tools =="
for t in git python3 scons cargo rustup java; do need "$t"; done
command -v cargo-ndk >/dev/null 2>&1 || { echo "missing: cargo-ndk (cargo install cargo-ndk)"; missing=1; }
command -v cbindgen >/dev/null 2>&1 || { echo "missing: cbindgen (cargo install cbindgen)"; missing=1; }

echo "== java =="
if command -v java >/dev/null 2>&1; then
  JVER="$(java -version 2>&1 | head -1 | grep -oE '[0-9]+' | head -1 || true)"
  if [ "${JVER:-0}" != "17" ]; then
    echo "warning: java major is '${JVER:-unknown}', Gradle 7.6 + AGP 7.4.2 expect JDK 17"
  fi
fi

echo "== android =="
[ -n "${ANDROID_HOME:-}" ] || { echo "missing: ANDROID_HOME"; missing=1; }
[ -n "${ANDROID_NDK_ROOT:-}" ] || { echo "missing: ANDROID_NDK_ROOT (use the NDK version pinned in godot/platform/android/java/build.gradle)"; missing=1; }

if [ "$missing" -eq 0 ]; then
  echo "environment looks good."
fi
exit "$missing"
