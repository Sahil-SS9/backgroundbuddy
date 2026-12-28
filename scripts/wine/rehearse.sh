#!/usr/bin/env bash
# Inside the container: drives the real Windows app under Wine with simulated keys and mouse.
set -u
export DISPLAY=:9 WINEDEBUG=-all WINEPREFIX=/tmp/h/wine LIBGL_ALWAYS_SOFTWARE=1
out=/out
mkdir -p /tmp/h
Xvfb :9 -screen 0 1600x900x24 >/dev/null 2>&1 &
sleep 1; openbox >/dev/null 2>&1 &
socat TCP-LISTEN:8765,bind=127.0.0.1,fork,reuseaddr UNIX-CONNECT:/api.sock &
wineboot -i >/dev/null 2>&1; wineserver -w
mkdir -p /tmp/app; cp /appexe/backgroundbuddy.exe /pairing/pairing.json /audio/audio.wav /tmp/app/
cd /tmp/app
BB_AUDIO_FILE=/tmp/app/audio.wav wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
app=$!
snap() { import -window root "$out/$1.png"; }
wait_window() { timeout 30 xdotool search --sync --name "$1" | tail -1; }
hold() { xdotool keydown "$1"; sleep "$2"; xdotool keyup "$1"; }

main=$(wait_window "BackgroundBuddy test|BackgroundBuddy$|BackgroundBuddy")
[ -z "$main" ] && main=$(timeout 20 xdotool search --sync --name "BackgroundBuddy" | head -1)
sleep 3; snap 01-start

# 1. Dictate: F9 hold, release -> transcribe -> tidy chat -> typed
hold F9 1.3; sleep 6; snap 02-dictated

# 2. Ask (F8): a request -> approval card -> click the action button
hold F8 1.3; sleep 4; snap 03-card
card=$(timeout 10 xdotool search --name "BackgroundBuddy card" | tail -1)
if [ -n "$card" ]; then
  eval "$(xdotool getwindowgeometry --shell "$card")"
  echo "card at $X,$Y ${WIDTH}x$HEIGHT" > "$out/card-geometry.txt"
  clicked=""
  # the action button is the right-hand one; try a few positions until the card closes
  for yy in $((Y + 95)) $((Y + 105)) $((Y + 115)) $((Y + 85)); do
    for xx in $((X + WIDTH * 55 / 100)) $((X + WIDTH * 50 / 100)); do
      xdotool mousemove "$xx" "$yy" sleep 0.2 click 1 sleep 0.7
      if ! xdotool search --name "BackgroundBuddy card" >/dev/null 2>&1; then clicked="$xx,$yy"; break 2; fi
    done
  done
  echo "clicked $clicked" >> "$out/card-geometry.txt"
fi
sleep 3; snap 04-after-card

# 3. Point & ask (F7): hold, drag a region, release
xdotool keydown F7; sleep 1.5; snap 05-overlay
xdotool mousemove 300 200 mousedown 1 sleep 0.2 mousemove 500 380 sleep 0.2 mousemove 700 500 sleep 0.3 mouseup 1
sleep 0.5; snap 05b-marked; xdotool keyup F7; sleep 5; snap 06-answer

kill $app 2>/dev/null
sleep 1
cp -r /tmp/app /out/app-home 2>/dev/null
wineserver -k 2>/dev/null
true
