#!/usr/bin/env bash
# Export patches from the Godot 4.1.4 base to the current fork state
# Usage: ./scripts/export-patches.sh

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_DIR="$ROOT/godot"
PATCHES_DIR="$ROOT/patches"
BASE_COMMIT_FILE="$ROOT/build/GODOT_BASE_COMMIT"

if [ ! -f "$BASE_COMMIT_FILE" ]; then
    echo "ERROR: $BASE_COMMIT_FILE not found. Run ./scripts/bootstrap.sh first."
    exit 1
fi

BASE_COMMIT=$(cat "$BASE_COMMIT_FILE")
echo "Base commit: $BASE_COMMIT"

mkdir -p "$PATCHES_DIR"

# Get list of modified files in godot/ (excluding build artifacts)
cd "$GODOT_DIR"
CHANGED_FILES=$(mktemp)
git diff --name-only "$BASE_COMMIT" -- \
    ':!**/*.o' ':!**/*.a' ':!**/*.so' ':!**/*.apk' ':!**/*.zip' \
    ':!**/*.gen.cpp' ':!**/*.gen.h' ':!**/register_platform_apis.gen.cpp' \
    ':!**/*.template_debug.*' ':!**/*.template_release.*' \
    ':!**/libgodot.android.*.so' ':!bin/' ':!platform/android/java/.gradle/' \
    ':!platform/android/java/app/build/' ':!platform/android/java/lib/build/' \
    ':!platform/android/java/editor/build/' > "$CHANGED_FILES" 2>/dev/null || true

if [ ! -s "$CHANGED_FILES" ]; then
    echo "No changes detected."
    rm -f "$CHANGED_FILES"
    exit 0
fi

echo "Changed files:"
cat "$CHANGED_FILES"

# Remove stale patches first: the series is regenerated from scratch so that
# removed/renamed files never leave orphaned patches behind (stale patches
# with colliding numbers corrupt `git apply patches/*.patch` in CI).
rm -f "$PATCHES_DIR"/*.patch

# Generate patch series (--binary so modified icons/images apply cleanly)
patch_num=1
while IFS= read -r file; do
    [ -z "$file" ] && continue
    patch_file="$PATCHES_DIR/$(printf "%04d" $patch_num)-$(echo "$file" | sed 's|/|_|g').patch"
    echo "Generating $patch_file..."
    git diff --binary "$BASE_COMMIT" -- "$file" > "$patch_file"
    patch_num=$((patch_num + 1))
done < "$CHANGED_FILES"

rm -f "$CHANGED_FILES"

echo "Done. Patches in $PATCHES_DIR/"
ls -la "$PATCHES_DIR/"