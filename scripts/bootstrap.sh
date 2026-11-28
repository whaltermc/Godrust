#!/usr/bin/env bash
# Clones Godot 4.1.4-stable, creates the rust-android branch and links the gdx_rust module.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GODOT_DIR="$ROOT/godot"
TAG="4.1.4-stable"

"$ROOT/scripts/check-env.sh" || echo "WARNING: fix the items above before building (cloning continues)."

if [ ! -d "$GODOT_DIR/.git" ]; then
  git clone --depth 1 --branch "$TAG" https://github.com/godotengine/godot.git "$GODOT_DIR"
fi

cd "$GODOT_DIR"
git checkout -B rust-android
ln -sfn "$ROOT/godot-module/gdx_rust" "$GODOT_DIR/modules/gdx_rust"

# Keep the module link out of git status
grep -qxF 'modules/gdx_rust' .git/info/exclude 2>/dev/null || echo 'modules/gdx_rust' >> .git/info/exclude

mkdir -p "$ROOT/build"
git rev-parse HEAD > "$ROOT/build/GODOT_BASE_COMMIT"

rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android || true

# Make gradlew executable
chmod +x "$GODOT_DIR/platform/android/java/gradlew"

echo "Godot $TAG ready in $GODOT_DIR (branch rust-android)."
echo "Next: ./scripts/build-android.sh, then give your agent AGENTS.md and docs/PROMPT.md."
