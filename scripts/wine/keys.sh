#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# Every talk key held for a long time, over text that is selected: nothing may be typed by the
# held key itself, and each one has to answer. Prints PASS or FAIL.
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

printf 'the parcel comes friday' > one.txt
wine notepad one.txt >/dev/null 2>&1 & until_ 'seen ".*Notepad"' 200; sleep 1
pad=$(xdotool search --onlyvisible --name Notepad | tail -1); xdotool windowactivate --sync "$pad"; sleep 0.5
saved() { xdotool windowactivate --sync "$pad"; xdotool key ctrl+s; sleep 0.8; cat one.txt; }

# does a held key repeat here at all, as it does on a real keyboard? otherwise this proves nothing
xdotool key ctrl+End; xdotool keydown x; sleep 1.5; xdotool keyup x; sleep 0.3
n=$(saved | tr -cd x | wc -c); [ "$n" -gt 5 ]; say $? "a held key repeats in this test" "$n times"
xdotool key ctrl+a; xdotool type 'the parcel comes friday'; sleep 0.5

xdotool key ctrl+a; sleep 0.3; press r; sleep 3.5; snap k1-rewrite; let_go r
until_ 'grep -qE "Rewritten|Select some|could not be read|Not typed" backgroundbuddy.log' 60; sleep 0.8; snap k2-rewritten
got=$(saved); [ "$got" = "Short." ]; say $? "rewrite replaces the text, and the held key types nothing" "$got"

for k in d a s; do
  before=$(grep -c MATCH backgroundbuddy.log); b=$(saved)
  xdotool key ctrl+End; press "$k"; sleep 3; snap "k3-$k"; seen 'BackgroundBuddy glass'; say $? "holding $k brings up the glass"
  let_go "$k"; sleep 1
  [ $(($(grep -c MATCH backgroundbuddy.log) - before)) = 1 ]; say $? "holding $k counts once"
  xdotool key Escape; sleep 3
  a=$(saved | tr -cd "$k" | wc -c); [ "$a" -lt $(( $(printf %s "$b" | tr -cd "$k" | wc -c) + 6 )) ]; say $? "holding $k types no $k" "$(saved | cut -c1-80)"
done
# the key that he said did nothing: right after a request, with its answer still on the screen
until_ 'grep -q "Waiting for your approval" backgroundbuddy.log' 30
before=$(grep -c "MATCH Ask" backgroundbuddy.log)
press s; sleep 1.5; seen 'BackgroundBuddy mark'; say $? "ask about the screen answers while something else is open"; let_go s
[ "$(grep -c 'MATCH Ask' backgroundbuddy.log)" -gt "$before" ]; say $? "and its key was heard"
cp backgroundbuddy.log one.txt "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
