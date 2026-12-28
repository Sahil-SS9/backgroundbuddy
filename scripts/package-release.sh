#!/usr/bin/env bash

# Builds the Windows release zip: dist/release/backgroundbuddy-windows-x64.zip and its .sha256.
# Run scripts/windows-build.sh first (or this script with --build).
set -euo pipefail
here=$(cd "$(dirname "$0")/.." && pwd)
cd "$here"
[ "${1:-}" = "--build" ] && bash scripts/windows-build.sh
version=$(awk -F'"' '/^version = /{print $2; exit}' app/Cargo.toml)
[ -f dist/backgroundbuddy.exe ] || { echo "dist/backgroundbuddy.exe is missing: run scripts/windows-build.sh first"; exit 1; }
[ -f dist/WebView2Loader.dll ] || { echo "dist/WebView2Loader.dll is missing"; exit 1; }
[ -d dist/ears ] || { echo "dist/ears is missing: run scripts/ears.sh win dist/ears (windows-build.sh does it)"; exit 1; }
[ -d dist/senses ] || { echo "dist/senses is missing: run scripts/windows-build.sh"; exit 1; }

name=backgroundbuddy-windows-x64
out="dist/release/$name"
rm -rf "$out"
mkdir -p "$out/cua" "$out/plugin"
cp dist/backgroundbuddy.exe dist/WebView2Loader.dll LICENSE NOTICE README.md "$out/"
cp -r dist/ears dist/senses "$out/"
cp scripts/install-windows.ps1 scripts/uninstall-windows.ps1 "$out/"
cp -r plugin/backgroundbuddy "$out/plugin/"
rm -rf "$out/plugin/backgroundbuddy/__pycache__"
mkdir -p "$out/docs"
mkdir -p "$out/docs/images"
cp docs/PRIVACY.md docs/SAFETY.md "$out/docs/" 2>/dev/null || true
cp docs/images/*.png "$out/docs/images/" 2>/dev/null || true

# Cua (MIT, 0.86.0) ships as its checked zip; the installer unpacks it beside the program.
cua_zip=${BB_CUA_ZIP:-}
if [ -f "$cua_zip" ]; then
  echo "876dbfddc046537d24d56af357d7ea08469d2744a547b7601e955c1c8593f71f  $cua_zip" | sha256sum --quiet -c -
  cp "$cua_zip" "$out/cua/"
else
  echo "note: Cua zip not found at $cua_zip; the release works without it (optional)"
  rmdir "$out/cua"
fi

mkdir -p dist/release
zipfile="dist/release/$name.zip"
rm -f "$zipfile"
(cd "dist/release" && zip -qr "$name.zip" "$name")
(cd dist/release && sha256sum "$name.zip" > "$name.zip.sha256")
echo "built: $here/$zipfile ($(du -h "$zipfile" | cut -f1))"
cat "dist/release/$name.zip.sha256"
