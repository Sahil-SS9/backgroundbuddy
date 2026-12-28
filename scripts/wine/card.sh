#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# Only the card, many times over: is every yes sent once, and does Notepad get the focus back?
set -u
export WINEDLLOVERRIDES="mscoree=;mshtml=" USER=wine DISPLAY=:9 WINEDEBUG=-all WINEPREFIX=/tmp/h/wine LIBGL_ALWAYS_SOFTWARE=1
export WEBVIEW2_BROWSER_EXECUTABLE_FOLDER='Z:\webview2' WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--no-sandbox --disable-gpu"
out=/out; mkdir -p /tmp/h /tmp/app; bad=0; W=1280; H=1024 # Xvfb always reports a monitor of this size
Xvfb :9 -screen 0 "${W}x${H}x24" >/dev/null 2>&1 & sleep 1; openbox >/dev/null 2>&1 & picom --backend xrender >/dev/null 2>&1 &
magick -size "${W}x${H}" gradient:'#3a4766'-'#131724' /tmp/bg.png; feh --no-fehbg --bg-fill /tmp/bg.png
socat TCP-LISTEN:8765,bind=127.0.0.1,fork,reuseaddr UNIX-CONNECT:/api.sock &
wineboot -i >/dev/null 2>&1
# Wine shows an empty page unless the web view believes in an old Windows; the app itself does not
DPI=${DPI:-96}; wine reg add 'HKCU\Control Panel\Desktop' /v LogPixels /t REG_DWORD /d "$DPI" /f >/dev/null 2>&1
wine reg add 'HKCU\Software\Wine\AppDefaults\msedgewebview2.exe' /v Version /d win7 /f >/dev/null 2>&1; wineserver -w
cp /appexe/* /in/* /tmp/app/; cd /tmp/app
say() { if [ "$1" = 0 ]; then echo "PASS  $2"; else echo "FAIL  $2${3:+ ($3)}"; bad=1; fi; }
snap() { import -window root "$out/$1.png"; }
front() { xdotool getwindowname "$(xdotool getactivewindow 2>/dev/null)" 2>/dev/null; }
calls() { grep -c "$1" "$out/calls.jsonl"; }
until_() { for _ in $(seq 1 "${2:-80}"); do eval "$1" && return 0; sleep 0.1; done; return 1; }
seen() { xdotool search --onlyvisible --name "^$1\$" >/dev/null 2>&1; }
press() { xdotool keydown Control_L keydown Alt_L keydown "$1"; }
let_go() { xdotool keyup "$1" keyup Alt_L keyup Control_L; }

BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
until_ '[ "$(grep -c "ready after" backgroundbuddy.log 2>/dev/null)" = 3 ]' 400
[ "$(grep -c 'ready after' backgroundbuddy.log)" = 3 ]; say $? "all three windows open"
sleep 3; snap 01-main
seen BackgroundBuddy; say $? "the main window shows"
seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "nothing floats while nothing happens"
wine notepad >/dev/null 2>&1 & until_ 'seen ".*Notepad"' 200; sleep 1
pad=$(xdotool search --onlyvisible --name Notepad | tail -1); xdotool windowactivate --sync "$pad" windowmove "$pad" 60 620; sleep 0.5


at=$((212 * DPI / 96)); x=$((W / 2 + 90 * DPI / 96)); n=${ROUNDS:-10}; sent=0; kept=0
for i in $(seq 1 "$n"); do
  xdotool mousemove 30 300; xdotool windowactivate --sync "$pad"; sleep 0.3
  was=$(calls approval); cards=$(grep -c 'Waiting for your approval' backgroundbuddy.log)
  press a; sleep 1; let_go a; until_ '[ "$(grep -c "Waiting for your approval" backgroundbuddy.log)" -gt '"$cards"' ]'; sleep 1.5
  xdotool mousemove "$x" "$at" sleep 0.3 click 1; sleep "${GAP:-0.7}"; [ "$(calls approval)" = "$was" ] || echo "round $i: a plain click was a yes"
  xdotool mousedown 1; sleep 0.35; [ "$i" -le 3 ] && snap "round-$i"; sleep 0.75; xdotool mouseup 1; until_ '[ "$(calls approval)" -gt '"$was"' ]' 20
  sleep 0.8; now=$(calls approval); f=$(front)
  [ $((now - was)) = 1 ] && sent=$((sent + 1)) || echo "round $i: $((now - was)) yes"
  case "$f" in *Notepad*) kept=$((kept + 1));; *) echo "round $i: in front is $f";; esac
  if [ "$now" = "$was" ]; then xdotool mousemove $((W / 2 - 170 * DPI / 96)) "$at" sleep 0.3 click 1; sleep 0.5; fi
  sleep 2.6
done
[ "$sent" = "$n" ]; say $? "every held yes was sent once" "$sent of $n"
[ "$kept" = "$n" ]; say $? "Notepad had the focus back every time" "$kept of $n"
cp backgroundbuddy.log "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
