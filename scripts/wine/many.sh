#!/usr/bin/env bash
# Inside the container: dictates many times into a Wine Notepad and counts how many arrive.
# $1 = tries, $2 = milliseconds another program holds the clipboard after each change (0 = none)
# $3 = notepad (one of Windows' own boxes) or paste (a box that only takes a real paste)
set -u
export DISPLAY=:9 WINEDEBUG=-all WINEPREFIX=/tmp/h/wine LIBGL_ALWAYS_SOFTWARE=1
tries=$1; hog=$2; into=$3; out=/out; mkdir -p /tmp/h /tmp/app
Xvfb :9 -screen 0 1600x900x24 >/dev/null 2>&1 &
sleep 1; openbox >/dev/null 2>&1 &
socat TCP-LISTEN:8765,bind=127.0.0.1,fork,reuseaddr UNIX-CONNECT:/api.sock &
wineboot -i >/dev/null 2>&1; wineserver -w
cp /appexe/backgroundbuddy.exe /appexe/WebView2Loader.dll /in/pairing.json /in/config.json /tmp/app/; cp /in/voice.wav /tmp/app/audio.wav
cd /tmp/app; printf '' > one.txt
if [ "$into" = paste ]; then wine /appexe/paste_box.exe one.txt & else wine notepad one.txt & fi; sleep 3
[ "$hog" -gt 0 ] && { wine /appexe/clip_hog.exe "$hog" > "$out/hog.txt" 2>&1 & sleep 1; }
BB_NO_SCREENS=1 BB_AUDIO_FILE=/tmp/app/audio.wav wine backgroundbuddy.exe > "$out/app.log" 2>&1 & app=$!
timeout 30 xdotool search --sync --name 'BackgroundBuddy$' >/dev/null; sleep 4
one=$(timeout 30 xdotool search --sync --name one | tail -1)
for _ in $(seq 1 "$tries"); do
  xdotool windowactivate --sync "$one"; sleep 0.2
  xdotool keydown ctrl keydown alt keydown d; sleep 0.6; xdotool keyup d keyup alt keyup ctrl
  sleep 1.6
  xdotool key End key Return; sleep 0.2
done
import -window root "$out/end.png"
[ "$into" = paste ] || xdotool key ctrl+s; sleep 1; cp one.txt "$out/one.txt"; cp one.txt.keys "$out/keys.txt" 2>/dev/null; cp backgroundbuddy.log "$out/"
kill $app 2>/dev/null; wineserver -k 2>/dev/null; true
