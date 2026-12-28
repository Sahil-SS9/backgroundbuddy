#!/usr/bin/env bash
# On the host: the real app on a hidden Linux screen, without network. Exit code 1 if anything
# a person would notice goes wrong. Pictures are left in the folder that is printed.
# Usage: scripts/linux/rehearse-host.sh [light]
set -eu
here=$(cd "$(dirname "$0")/../.." && pwd); theme=${1:-dark}
out="$HOME/.hermes/cache/scratch/bb-linux-$theme"; rm -rf "$out"; mkdir -p "$out/in" "$out/bin"
(cd "$here/app/ui" && node build.mjs > /dev/null)
(cd "$here/app" && cargo build --release --features rehearse 2>&1 | tail -1)
cp "$here/app/target/release/backgroundbuddy" "$out/bin/"
docker image inspect backgroundbuddy-linux > /dev/null 2>&1 || docker build -q -t backgroundbuddy-linux "$here/scripts/linux"
printf '{"url": "http://127.0.0.1:8765", "token": "t"}\n' > "$out/in/pairing.json"
printf '{"appearance": {"theme": "%s"}, "hotkeys": {"talk": "Ctrl+Win", "dictate": "Ctrl+Alt+D", "rewrite": "Ctrl+Alt+R", "command": "Ctrl+Alt+A", "ask": "Ctrl+Alt+S"}}\n' "$theme" > "$out/in/config.json"
/usr/bin/python3 - "$out/in/voice.wav" <<'PY'
import math, struct, sys, wave
with wave.open(sys.argv[1], "wb") as w:  # about as loud and as uneven as somebody talking
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(16000)
    w.writeframes(b"".join(struct.pack("<h", int(7000 * abs(math.sin(i / 2600)) * math.sin(i / 12))) for i in range(32000)))
PY
: > "$out/calls.jsonl"; chmod -R a+rwX "$out"
code=0
docker run --rm --init --network none --memory 6g --cpus 8 \
  -v "$here:/repo:ro" -v "$out/bin:/bin-in:ro" -v "$out/in:/in:ro" -v "$out:/out" backgroundbuddy-linux \
  sh -c "timeout 200 bash /repo/scripts/linux/rehearse.sh; code=\$?; chown -R $(id -u):$(id -g) /out; exit \$code" || code=$?
echo "pictures: $out"
exit $code
