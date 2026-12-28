#!/usr/bin/env bash
# Inside the container: the real Windows app dictates into a real (Wine) Notepad.
# What stands in the saved file afterwards is what counts, not what the app says.
set -u
export DISPLAY=:9 WINEDEBUG=-all WINEPREFIX=/tmp/h/wine LIBGL_ALWAYS_SOFTWARE=1
out=/out; mkdir -p /tmp/h /tmp/app
Xvfb :9 -screen 0 1600x900x24 >/dev/null 2>&1 &
sleep 1; openbox >/dev/null 2>&1 &
socat TCP-LISTEN:8765,bind=127.0.0.1,fork,reuseaddr UNIX-CONNECT:/api.sock &
wineboot -i >/dev/null 2>&1; wineserver -w
cp /appexe/backgroundbuddy.exe /appexe/WebView2Loader.dll /in/pairing.json /in/config.json /tmp/app/
cp /in/voice.wav /tmp/app/audio.wav
cd /tmp/app
snap() { import -window root "$out/$1.png"; }
window() { timeout 30 xdotool search --sync --name "$1" | tail -1; }
front() { xdotool windowactivate --sync "$1"; sleep 0.4; }
# hold the talk keys; $1 = seconds of talking, $2 = seconds Ctrl+Alt stay down after D is up
talk() { xdotool keydown ctrl keydown alt keydown d; sleep "$1"; xdotool keyup d; sleep "$2"; xdotool keyup alt keyup ctrl; }
saved() { front "$1"; xdotool key ctrl+s; sleep 0.8; }

printf '' > one.txt; printf '' > two.txt
wine notepad one.txt & sleep 2; wine notepad two.txt & sleep 2
BB_NO_SCREENS=1 BB_AUDIO_FILE=/tmp/app/audio.wav wine backgroundbuddy.exe > "$out/app.log" 2>&1 & app=$!
for _ in $(seq 60); do grep -q 'keyboard listener started' backgroundbuddy.log 2>/dev/null && break; sleep 0.5; done; sleep 2
one=$(window "one"); two=$(window "two")
echo "notepads: one=$one two=$two" > "$out/windows.txt"

# 1. fingers stay on Ctrl+Alt for a second after the talk key: the text must wait for them
front "$one"; talk 1.2 1.0; sleep 0.3; snap 1-while; sleep 2.5; saved "$one"; cp one.txt "$out/1-held.txt"

# 2. quick release
front "$one"; talk 1.2 0; sleep 2.5; saved "$one"; cp one.txt "$out/2-quick.txt"

# 3. the person goes on in another window while the words are still being read
touch /out/slow; front "$one"; talk 1.2 0; front "$two"; sleep 6; snap 3-switched; rm -f /out/slow
saved "$one"; saved "$two"; cp one.txt "$out/3-one.txt"; cp two.txt "$out/3-two.txt"

# 4. a muted microphone
cp /in/silence.wav /tmp/app/audio.wav; front "$one"; talk 1.2 0; sleep 2.5; saved "$one"; cp one.txt "$out/4-muted.txt"

kill $app 2>/dev/null; sleep 1; cp backgroundbuddy.log "$out/" 2>/dev/null; wineserver -k 2>/dev/null; true
