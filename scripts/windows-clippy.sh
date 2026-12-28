#!/usr/bin/env bash
# Lint and compile-check the Windows target in the sealed build container.
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --memory 12g --cpus 12 \
  -v "$here:/src" -v "$HOME/bb-shared/target:/target" -v "$HOME/bb-shared/cargo:/usr/local/cargo/registry" \
  -w /src/app -e CARGO_TARGET_DIR=/target backgroundbuddy-build \
  bash -ec 'cargo fmt --check; echo fmt-ok
    cargo clippy --release --target x86_64-pc-windows-gnu --all-targets -- -D warnings
    cargo test --release --target x86_64-pc-windows-gnu --no-run'
