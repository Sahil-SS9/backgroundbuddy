#!/usr/bin/env bash
# Build the Windows exe in the sealed container. Usage: scripts/windows-build.sh [debug]
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
profile=release; [ "${1:-}" = debug ] && profile=debug
mkdir -p "$here/dist" "$HOME/bb-shared/target" "$HOME/bb-shared/cargo"
(cd "$here/app/ui" && node build.mjs)
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --memory 12g --cpus 12 \
  -v "$here:/src" -v "$HOME/bb-shared/target:/target" -v "$HOME/bb-shared/cargo:/usr/local/cargo/registry" \
  -w /src/app -e CARGO_TARGET_DIR=/target backgroundbuddy-build \
  cargo build --profile "$profile" --target x86_64-pc-windows-gnu
cp "$HOME/bb-shared/target/x86_64-pc-windows-gnu/$profile/backgroundbuddy.exe" "$here/dist/"
# the program does not start without this file of Microsoft's next to it
cp "$HOME"/bb-shared/cargo/src/index.crates.io-*/webview2-com-sys-0.38.2/x64/WebView2Loader.dll "$here/dist/"
# what the hidden page needs to hear clicks and see gestures
rm -rf "$here/dist/senses"; cp -r "$here/app/ui/dist/senses" "$here/dist/"
# its own ear: the speech models and the library that runs them (scripts/ears.sh gets them)
"$here/scripts/ears.sh" win "$here/dist/ears"
echo "built: $here/dist/backgroundbuddy.exe"
