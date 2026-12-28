#!/usr/bin/env bash
# Inside the container: the real app with its real windows, a real mouse, and a text window
# that somebody is writing in. Prints PASS or FAIL for what can be seen from outside.
set -u
export DISPLAY=:9 LIBGL_ALWAYS_SOFTWARE=1 WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 HOME=/tmp/home GDK_BACKEND=x11 NO_AT_BRIDGE=1
out=/out; mkdir -p /tmp/home /tmp/app; bad=0
W=1280; H=1024 # Xvfb always reports a monitor of this size, whatever its screen is
Xvfb :9 -screen 0 "${W}x${H}x24" >/dev/null 2>&1 & sleep 1
openbox >/dev/null 2>&1 & picom --backend xrender >/dev/null 2>&1 & sleep 1
magick -size "${W}x${H}" gradient:'#3a4766'-'#131724' /tmp/bg.png; feh --no-fehbg --bg-fill /tmp/bg.png
python3 /repo/scripts/fake_bridge.py 8765 "$out/calls.jsonl" > "$out/fake.log" 2>&1 &
cp /bin-in/backgroundbuddy /in/pairing.json /in/config.json /in/voice.wav /tmp/app/; cd /tmp/app; mkfifo keys
xterm -T "Reply to Anna - Editor" -geometry 90x20+40+620 -fa Monospace -fs 12 -e sh -c 'stty -echo -icanon; cat > /tmp/app/written.txt' & sleep 1.5
editor=$(xdotool search --name 'Reply to Anna' | tail -1)

say() { if [ "$1" = 0 ]; then echo "PASS  $2"; else echo "FAIL  $2${3:+ ($3)}"; bad=1; fi; }
snap() { import -window root "$out/$1.png"; }
key() { echo "$1 $2" > keys; }
seen() { xwininfo -name "$1" 2>/dev/null | grep -q 'IsViewable'; }
front() { xdotool getactivewindow; }
calls() { grep -c "$1" "$out/calls.jsonl"; }
until_() { for _ in $(seq 1 60); do eval "$1" && return 0; sleep 0.1; done; return 1; }

BB_KEYS=/tmp/app/keys BB_AUDIO_FILE=/tmp/app/voice.wav ./backgroundbuddy > "$out/app.log" 2>&1 & app=$!
until_ '[ "$(grep -c "ready after" backgroundbuddy.log 2>/dev/null)" = 3 ]'
[ "$(grep -c 'ready after' backgroundbuddy.log)" = 3 ]; say $? "all three windows open"
sleep 2; snap 01-main
seen BackgroundBuddy; say $? "the main window shows"
seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "nothing floats while nothing happens"

xdotool windowactivate --sync "$editor"; sleep 0.4
key dictate down; sleep 1.2; snap 02-listening
seen 'BackgroundBuddy glass'; say $? "the glass shows while he talks"
[ "$(front)" = "$editor" ]; say $? "his window keeps the focus while the glass shows"
key dictate up; until_ '[ -s written.txt ]'; sleep 0.5; snap 03-done
[ "$(cat written.txt)" = "Hello there this is a test" ]; say $? "the words arrive in his window" "$(cat written.txt)"
[ "$(front)" = "$editor" ]; say $? "his window still has the focus afterwards"
sleep 3; seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "the glass goes away by itself"

# a click next to the capsule must reach what is behind it
key dictate down; sleep 1
xdotool mousemove $((W / 2)) 45 sleep 0.2; under=$(xdotool getmouselocation --shell | sed -n 's/WINDOW=//p')
glass=$(xdotool search --name 'BackgroundBuddy glass' | tail -1)
[ "$under" != "$glass" ]; say $? "clicks go through the glass while he talks"
key dictate up; sleep 3.5

key act down; sleep 1; key act up; until_ 'grep -q "Waiting for your approval" backgroundbuddy.log'; sleep 1.8; snap 04-card
[ "$(front)" = "$editor" ]; say $? "a card does not take the focus"
xdotool mousemove 60 300 sleep 0.2; under=$(xdotool getmouselocation --shell | sed -n 's/WINDOW=//p')
[ "$under" != "$glass" ]; say $? "next to the card, clicks go through"
# the yes is on the right half of the card's last row; look for it by its colour
at=$(python3 - "$out/04-card.png" "$W" <<'PY'
import subprocess, sys
png, w = sys.argv[1], int(sys.argv[2])
raw = subprocess.run(["magick", png, "-crop", f"520x520+{w // 2 - 20}+0", "+repage", "-depth", "8", "rgb:-"], capture_output=True).stdout
rows = []
for y in range(520):
    line = raw[y * 1560:(y + 1) * 1560]
    n = sum(1 for x in range(520) if line[3 * x] > line[3 * x + 2] + 10)
    rows.append(n)
ys = [y for y, n in enumerate(rows) if n > 120]
# the main window shows the same card further down, so only the first button counts
first = [y for y in ys if y < ys[0] + 60]
print(first[len(first) // 2] if first else -1)
PY
)
echo "      the yes is at y=$at"
xdotool mousemove $((W / 2 + 90)) "$at" sleep 0.2 click 1; sleep 0.9
[ "$(calls approval)" = 0 ]; say $? "a plain click sends no yes"
xdotool mousedown 1; sleep 0.45; snap 05-holding; sleep 0.7; xdotool mouseup 1; until_ '[ "$(calls approval)" -gt 0 ]'; sleep 0.5; snap 06-approved
[ "$(calls '"choice": "once"')" = 1 ]; say $? "holding sends exactly one yes" "$(grep approval "$out/calls.jsonl" | cut -c1-200)"
[ "$(front)" = "$editor" ]; say $? "pressing the card does not take the focus"
sleep 4

key ask down; sleep 1.2
xdotool mousemove 400 225 mousedown 1 sleep 0.1 mousemove 700 400 sleep 0.1 mousemove 1200 675 sleep 0.3; snap 07-marking; xdotool mouseup 1; sleep 0.3
key ask up; until_ 'ls "$out"/image-*.png >/dev/null 2>&1'; sleep 1.6; snap 08-answer
size=$(magick identify -format '%wx%h' "$out/image-1.png" 2>/dev/null)
python3 -c "import sys; w,h=map(int,'${size:-0x0}'.split('x')); sys.exit(not (abs(w-800)<6 and abs(h-450)<6))"; say $? "exactly the marked part is sent" "$size"
seen 'BackgroundBuddy mark'; [ $? = 1 ]; say $? "the sheet is gone afterwards"

! grep -qiE 'hello there|rehearsal|what is this' backgroundbuddy.log; say $? "the log holds no spoken word"
kill -0 $app 2>/dev/null; say $? "the app is still running"
ps -o rss= -C backgroundbuddy | awk '{s+=$1} END {printf "      memory: the app %d MB", s/1024}'; ps -eo rss,comm | awk '/WebKit/ {s+=$1} END {printf ", its web views %d MB\n", s/1024}'
cp backgroundbuddy.log today.json written.txt "$out/" 2>/dev/null
exit $bad
