#!/usr/bin/env bash
# On the host: how often does dictated text arrive, and does the app know when it did not?
# BB_EXE tests another build; BB_NAME lets several runs go at once.
# Usage: scripts/wine/many-host.sh [tries] [milliseconds another program holds the clipboard] [notepad|paste]
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd); tries=${1:-12}; hog=${2:-0}; into=${3:-notepad}; port=${BB_PORT:-$(/usr/bin/python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')}
out="$HOME/.hermes/cache/scratch/bb-wine-many-$into-$hog${BB_NAME:-}"; rm -rf "$out"; mkdir -p "$out/in" "$out/exe"
cp "${BB_EXE:-$here/dist/backgroundbuddy.exe}" "$out/exe/backgroundbuddy.exe"
cp "$here/dist/WebView2Loader.dll" "$out/exe/"
cp "$HOME/bb-shared/target/x86_64-pc-windows-gnu/release/examples/"{clip_hog,paste_box}.exe "$out/exe/"
printf '{"url": "http://127.0.0.1:8765", "token": "t"}\n' > "$out/in/pairing.json"
printf '{"hotkeys": {"talk": "Ctrl+Win", "dictate": "Ctrl+Alt+D", "rewrite": "Ctrl+Alt+R", "command": "Ctrl+Alt+A", "ask": "Ctrl+Alt+S"}}\n' > "$out/in/config.json"
/usr/bin/python3 - "$out/in/voice.wav" <<'PY'
import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
    w.writeframes(b"".join(struct.pack("<h", int(6000 * math.sin(i / 12))) for i in range(12000)))
PY
: > "$out/calls.jsonl"
BB_FAKE_WORDS="Hello there, this is a test." /usr/bin/python3 "$here/scripts/fake_bridge.py" "$port" "$out/calls.jsonl" > "$out/fake.log" 2>&1 & fake=$!
socat "UNIX-LISTEN:$out/api.sock,fork" TCP:127.0.0.1:$port & bridge=$!
trap 'kill $fake $bridge 2>/dev/null; rm -f "$out/api.sock"' EXIT
sleep 1
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --init --network none --memory 6g --cpus 8 \
  -v "$here/scripts/wine:/wine:ro" -v "$out/exe:/appexe:ro" -v "$out/in:/in:ro" -v "$out:/out" \
  -v "$out/api.sock:/api.sock" backgroundbuddy-build timeout 280 bash /wine/many.sh "$tries" "$hog" "$into" || true
/usr/bin/python3 - "$out" "$tries" "$hog" "$into" <<'PY'
import pathlib, sys
out, tries, hog = pathlib.Path(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
read = lambda n: (out / n).read_text("utf-8", "replace") if (out / n).exists() else ""
text, log = read("one.txt"), read("backgroundbuddy.log")
arrived = text.count("Hello there, this is a test.")
claimed = sum("app: Dictated: 6 words" in x for x in log.splitlines())
print(f"{sys.argv[4]}, clipboard held {hog} ms: {arrived} of {tries} arrived, the app says {claimed}"
      + ("" if arrived == claimed else "   <-- it does not know"))
sys.exit(arrived != tries or claimed != tries)
PY
