#!/usr/bin/env bash
# Prepare the Godot engine tree for CI.
#
# The godot/ checkout is not tracked by this repository: every engine change
# lives in patches/. This script clones the upstream 4.1.4-stable tag, replays
# the patch series on top of it and links in the gdx_rust module.
#
# Usage: ./scripts/ci-setup-godot.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_DIR="$ROOT/godot"
PATCHES_DIR="$ROOT/patches"
TAG="4.1.4-stable"

if [ ! -d "$GODOT_DIR/.git" ]; then
    echo "== Cloning Godot $TAG =="
    git clone --depth 1 --branch "$TAG" https://github.com/godotengine/godot.git "$GODOT_DIR"
fi

cd "$GODOT_DIR"
git checkout -B rust-android
git reset --hard
git clean -fdq -e modules/gdx_rust

echo "== Applying patch series ($(ls "$PATCHES_DIR"/*.patch | wc -l) patches) =="
git apply --whitespace=nowarn --binary "$PATCHES_DIR"/*.patch

echo "== Linking gdx_rust module =="
mkdir -p modules
ln -sfn ../../godot-module/gdx_rust modules/gdx_rust
chmod +x platform/android/java/gradlew

echo "Godot $TAG ready in $GODOT_DIR (branch rust-android)."
