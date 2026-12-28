#!/usr/bin/env bash
# On the host: rehearse the real Windows exe under Wine against a fake bridge.
# Usage: scripts/wine/rehearse-host.sh
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd)
out="$HOME/.hermes/cache/scratch/bb-wine"
rm -rf "$out"; mkdir -p "$out"
exe="$here/dist/backgroundbuddy.exe"
[ -f "$exe" ] || { echo "build first: scripts/windows-build.sh"; exit 1; }
printf '{"url": "http://127.0.0.1:8765", "token": "t"}\n' > "$out/pairing.json"
python3 - "$out/audio.wav" <<'PY'
import math, struct, sys, wave
w = wave.open(sys.argv[1], "wb"); w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
w.writeframes(b"".join(struct.pack("<h", int(8000 * math.sin(i / 12.0))) for i in range(16000 * 3 // 2)))
w.close()
PY
: > "$out/calls.jsonl"
/usr/bin/python3 "$here/scripts/fake_bridge.py" 8781 "$out/calls.jsonl" > "$out/fake.log" 2>&1 & fake=$!
rm -f "$out/api.sock"; socat "UNIX-LISTEN:$out/api.sock,fork" TCP:127.0.0.1:8781 & bridge=$!
trap 'kill $fake $bridge 2>/dev/null; rm -f "$out/api.sock"' EXIT
sleep 1
mkdir -p "$out/exe" "$out/pairing" "$out/audio"
cp "$exe" "$out/exe/backgroundbuddy.exe"
cp "$out/pairing.json" "$out/pairing/pairing.json"
cp "$out/audio.wav" "$out/audio/audio.wav"
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --init --memory 6g --cpus 8 \
  -v "$here/scripts/wine:/wine:ro" -v "$out/exe:/appexe:ro" -v "$out/pairing:/pairing:ro" \
  -v "$out/audio:/audio:ro" -v "$out:/out" -v "$out/api.sock:/api.sock" \
  -e WINEDEBUG=-all backgroundbuddy-build timeout 200 bash /wine/rehearse.sh || true
echo "---- calls"; cat "$out/calls.jsonl"
echo "---- files"; ls "$out"
