#!/usr/bin/env bash
# On the host: does dictated text really arrive in a Windows program? Uses the real exe,
# Wine's Notepad and a fake bridge. Usage: scripts/wine/typing-host.sh
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd); out="$HOME/.hermes/cache/scratch/bb-wine-typing"
rm -rf "$out"; mkdir -p "$out/in" "$out/exe"
cp "$here/dist/backgroundbuddy.exe" "$here/dist/WebView2Loader.dll" "$out/exe/"
printf '{"url": "http://127.0.0.1:8765", "token": "t"}\n' > "$out/in/pairing.json"
printf '{"hotkeys": {"talk": "Ctrl+Win", "dictate": "Ctrl+Alt+D", "rewrite": "Ctrl+Alt+R", "command": "Ctrl+Alt+A", "ask": "Ctrl+Alt+S"}}\n' > "$out/in/config.json"
/usr/bin/python3 - "$out/in" <<'PY'
import math, struct, sys, wave
for name, level in (("voice", 6000), ("silence", 0)):
    with wave.open(f"{sys.argv[1]}/{name}.wav", "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
        w.writeframes(b"".join(struct.pack("<h", int(level * math.sin(i / 12))) for i in range(24000)))
PY
: > "$out/calls.jsonl"
BB_FAKE_WORDS="Um, hello there. This is a test, and all of it, from the first word to the last, has to arrive in the box." \
  BB_FAKE_SLOW="$out/slow" /usr/bin/python3 "$here/scripts/fake_bridge.py" 8782 "$out/calls.jsonl" > "$out/fake.log" 2>&1 & fake=$!
socat "UNIX-LISTEN:$out/api.sock,fork" TCP:127.0.0.1:8782 & bridge=$!
trap 'kill $fake $bridge 2>/dev/null; rm -f "$out/api.sock"' EXIT
sleep 1
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --init --network none --memory 6g --cpus 8 \
  -v "$here/scripts/wine:/wine:ro" -v "$out/exe:/appexe:ro" -v "$out/in:/in:ro" -v "$out:/out" \
  -v "$out/api.sock:/api.sock" backgroundbuddy-build timeout 240 bash /wine/typing.sh || true
/usr/bin/python3 - "$out" <<'PY'
import json, pathlib, sys
out = pathlib.Path(sys.argv[1]); bad = 0
line = "Hello there. This is a test, and all of it, from the first word to the last, has to arrive in the box."
twice = f"{line} {line}"  # a space goes between two dictations
def read(name):
    p = out / name
    return p.read_text("utf-8", "replace").strip("\r\n\ufeff") if p.exists() else "<missing>"
def check(name, got, want):
    global bad
    ok = got == want; bad += not ok
    print(("PASS  " if ok else "FAIL  ") + name + ("" if ok else f"\n   got  {got!r}\n   want {want!r}"))
check("all of it arrives, although Ctrl+Alt were still held", read("1-held.txt"), line)
check("all of it arrives after a quick release", read("2-quick.txt"), twice)
check("nothing more goes into the window that was left", read("3-one.txt"), twice)
check("nothing lands in the window he went on in", read("3-two.txt"), "")
check("a muted microphone types nothing", read("4-muted.txt"), twice)
calls = [json.loads(x) for x in (out / "calls.jsonl").read_text().splitlines()]
paths = [c.get("path") for c in calls]
check("no model was asked", sum("chat" in (p or "") for p in paths), 0)
check("silence was never sent", sum("transcribe" in (p or "") for p in paths), 3)
log = read("backgroundbuddy.log")
print("\n".join(x for x in log.splitlines() if any(k in x for k in ("recorded", "transcribed", "text ready", "app:"))))
sys.exit(bool(bad))
PY
