#!/usr/bin/env bash
# Deprecated alias for ci-setup-engine.sh (kept so older docs/agent instructions keep working).
set -euo pipefail
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
exec "$DIR/ci-setup-engine.sh" "$@"
