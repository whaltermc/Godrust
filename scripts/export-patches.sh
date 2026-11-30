#!/usr/bin/env bash
# DEPRECATED — the patch-replay workflow is retired.
#
# The Godot engine is vendored at godot/ and patched directly:
#   edit godot/, build, commit as part of this repository.
# The old per-file patch series in patches/ has been removed; git history
# retains it if you ever need to compare against the 4.1.4-stable base.
echo "ERROR: export-patches.sh is obsolete." >&2
echo "The engine is vendored in godot/ — edit it directly and commit." >&2
exit 1
