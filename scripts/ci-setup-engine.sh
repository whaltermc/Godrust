#!/usr/bin/env bash
# CI: the vendored engine ships with the repository checkout — no clone, no
# patch replay. This verifies the layout and migrates the module if a push
# predates the layout change.
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$DIR/setup-engine.sh"
