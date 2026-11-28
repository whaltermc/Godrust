#!/usr/bin/env bash
# Deprecated alias for gen-ffi-header.sh (kept so older docs/agent instructions keep working).
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$DIR/gen-ffi-header.sh" "$@"
