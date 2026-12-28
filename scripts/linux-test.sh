#!/usr/bin/env bash
# Unit tests for the desktop app on this machine (Linux).
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here/app"
exec cargo test "$@"
