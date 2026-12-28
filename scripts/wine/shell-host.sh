#!/usr/bin/env bash
# On the host: the real Windows program with its real windows, under Wine, without network.
# Needs Microsoft's web view unpacked in ~/bb-shared/webview2/run (see docs/STAGES.md).
# Usage: [DPI=144] scripts/wine/shell-host.sh [light]     (144 is Windows at 150%)
#        TEST=card ROUNDS=10 scripts/wine/shell-host.sh      only the card, many times
set -eu
[ "${TEST:-}" = open ] && export BB_FAKE_WORDS='Open Notepad.'
[ "${TEST:-}" = desk ] && export BB_FAKE_MEANT=ACT BB_FAKE_WORDS='Minimise all my windows.|Bring my windows back.|Minimise this window.|When I say work mode, minimise everything, open Notepad and scroll.|Work mode!|Close this window.|Start scrolling.'
[ "${TEST:-}" = sense ] && export BB_FAKE_MEANT=ACT BB_FAKE_WORDS='When I click my fingers, minimise everything, open Notepad and scroll.|What did I miss?'
{ [ "${TEST:-}" = live ] || [ "${TEST:-}" = real ]; } && export BB_FAKE_MEANT=DO BB_FAKE_WORDS="${WORDS:-Click into this window and write hello from the screen.|Look around in this window.|No, look around at the top instead.|Press enter in this window.|Yes.}"
if [ "${TEST:-}" = room ]; then # real voices, the rig's speech service and the real model
  export BB_REAL_STT=${BB_REAL_STT:-http://127.0.0.1:8765/transcribe} BB_LIVE_MODEL=${BB_LIVE_MODEL:-http://spark-deep:8888/v1}
  [ -d "$HOME/bb-shared/ears/room" ] || env -u PYTHONPATH "$HOME/evals/audio/production-stack/.venv/bin/python" "$HOME/bb-shared/ears/room.py"
fi
[ "${TEST:-}" = hands ] && export BB_FAKE_MEANT=ACT BB_FAKE_WORDS='Put Anna in the name field, in the background.'
[ "${TEST:-}" = talk ] && export BB_FAKE_WORDS='Sounds good, see you there.|Make this more polite.|Open a new Notepad window. Open a new Notepad window.|Can you tell me what is on my screen?|Hey Hermes, send a note saying hello.|One more line.|Said with Ctrl down.|Held for a blink.|Never written.'
here=$(cd "$(dirname "$0")/../.." && pwd); theme=${1:-dark}; view=$(readlink -f "$HOME/bb-shared/webview2/run")
out="$HOME/.hermes/cache/scratch/bb-wine-${TEST:-shell}-$theme${BB_NAME:-}"; rm -rf "$out"; mkdir -p "$out/in" "$out/exe"
[ -f "$view/msedgewebview2.exe" ] || { echo "the web view is missing: $view"; exit 1; }
cp "$here/dist/backgroundbuddy.exe" "$here/dist/WebView2Loader.dll" "$out/exe/"
[ "${TEST:-}" = desk ] && cp "$HOME/bb-shared/overlay/overlay.exe" "$out/exe/" # built from overlay.c, see docs/STAGES.md
[ "${TEST:-}" = sense ] && cp -r "$here/dist/senses" "$out/exe/"
[ "${TEST:-}" = camera ] && cp -r "$here/dist/senses" "$out/exe/" && cp "${BB_FILM:?a film.mjpeg with swipes down in it}" "$out/exe/film.mjpeg"
[ "${TEST:-}" = room ] && cp -r "$here/dist/ears" "$out/exe/" && cp "$HOME"/bb-shared/ears/room/*.wav "$out/in/"
[ "${TEST:-}" = hands ] && cp -r "${BB_CUA_DIR:?a folder with cua-driver.exe}" "$out/exe/cua"
printf '{"url": "http://127.0.0.1:8765", "token": "t"}\n' > "$out/in/pairing.json"
printf '{"appearance": {"theme": "%s"}, "hotkeys": {"talk": "Ctrl+Win", "dictate": "Ctrl+Alt+D", "rewrite": "Ctrl+Alt+R", "command": "Ctrl+Alt+A", "ask": "Ctrl+Alt+S"}}\n' "$theme" > "$out/in/config.json"
[ "${TEST:-}" = room ] && sed -i 's/^{/{"dictation": {"listen": "always", "name": "Hey Buddy"}, /' "$out/in/config.json"
# the settings of 0.3.1, which had four keys: he must end up with one
[ "${TEST:-}" = talk ] && sed -i 's/"talk": "Ctrl+Win", //' "$out/in/config.json"
/usr/bin/python3 - "$out/in/voice.wav" <<'PY'
import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:  # about as loud and as uneven as somebody talking
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
    w.writeframes(b"".join(struct.pack("<h", int(7000 * abs(math.sin(i / 2600)) * math.sin(i / 12))) for i in range(32000)))
PY
: > "$out/calls.jsonl"
port=$(/usr/bin/python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])')
/usr/bin/python3 "$here/scripts/fake_bridge.py" "$port" "$out/calls.jsonl" > "$out/fake.log" 2>&1 & fake=$!
socat "UNIX-LISTEN:$out/api.sock,fork" TCP:127.0.0.1:$port & bridge=$!
trap 'kill $fake $bridge 2>/dev/null; rm -f "$out/api.sock"' EXIT
docker image inspect backgroundbuddy-linux > /dev/null 2>&1 || docker build -q -t backgroundbuddy-linux "$here/scripts/linux"
docker image inspect backgroundbuddy-wine > /dev/null 2>&1 || docker build -q -t backgroundbuddy-wine "$here/scripts/wine"
printf "root:x:0:0::/root:/bin/bash\nwine:x:%s:%s::/tmp:/bin/bash\n" "$(id -u)" "$(id -g)" > "$out/passwd"
sleep 1; code=0
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp --init --network none --memory 8g --cpus 12 --shm-size 1g -e DPI="${DPI:-96}" -e ROUNDS="${ROUNDS:-10}" \
  -v "$here/scripts/wine:/wine:ro" -v "$out/exe:/appexe:ro" -v "$out/in:/in:ro" -v "$out:/out" -v "$view:/webview2:ro" \
  -v "$out/passwd:/etc/passwd:ro" -v "$out/api.sock:/api.sock" backgroundbuddy-wine timeout 560 bash "/wine/${TEST:-shell}.sh" || code=$?
echo "pictures: $out"
exit $code
