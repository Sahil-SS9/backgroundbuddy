#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# A film instead of the webcam: a swipe down in front of the camera puts the window away. The
# camera, the question whether it may be used, and the models are those of the real web view.
# Prints PASS or FAIL.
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
cp -r /appexe/* /in/* /tmp/app/; cd /tmp/app
say() { if [ "$1" = 0 ]; then echo "PASS  $2"; else echo "FAIL  $2${3:+ ($3)}"; bad=1; fi; }
snap() { import -window root "$out/$1.png"; }
front() { xdotool getwindowname "$(xdotool getactivewindow 2>/dev/null)" 2>/dev/null; }
calls() { grep -c "$1" "$out/calls.jsonl"; }
until_() { for _ in $(seq 1 "${2:-80}"); do eval "$1" && return 0; sleep 0.1; done; return 1; }
seen() { xdotool search --onlyvisible --name "^$1\$" >/dev/null 2>&1; }
press() { xdotool keydown Control_L keydown Alt_L keydown "$1"; }
let_go() { xdotool keyup "$1" keyup Alt_L keyup Control_L; }

export BB_FILM='Z:\tmp\app\film.mjpeg'
echo '{"camera": false, "shortcuts": [{"when": "swipe_down", "do": ["minimise_this"]}]}' > shortcuts.json
BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
until_ '[ "$(grep -c "ready after" backgroundbuddy.log 2>/dev/null)" = 3 ]' 400
[ "$(grep -c 'ready after' backgroundbuddy.log)" = 3 ]; say $? "all three windows open"
sleep 3; snap 01-main
seen BackgroundBuddy; say $? "the main window shows"
seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "nothing floats while nothing happens"

log() { grep -c "$1" backgroundbuddy.log; }
start() { wine backgroundbuddy.exe >> "$out/app.log" 2>&1 & }
wine notepad >/dev/null 2>&1 & until_ 'seen "Untitled.*Notepad"' 200; sleep 8
seen 'Untitled.*Notepad' && [ "$(log 'camera:')" = 0 ] && [ "$(log 'window Sense')" = 0 ]; say $? "the camera stays off until he switches it on"

pkill -f backgroundbuddy.exe; sleep 2; sed -i 's/"camera": *false/"camera": true/' shortcuts.json; start
until_ '[ "$(log "window Sense ready")" = 1 ]' 500; say $? "switched on, the hidden page opens"
xdotool windowactivate --sync "$(xdotool search --onlyvisible --name 'Untitled.*Notepad' | tail -1)"; sleep 1; snap c1-before
until_ '[ "$(log "camera: on")" = 1 ]' 100; say $? "it starts to look"
until_ '[ "$(log "saw: SwipeDown")" -ge 1 ]' 1100; say $? "a swipe down is seen" "$(grep -iE 'camera|saw|sense|gesture' backgroundbuddy.log | tail -5)"
until_ '[ "$(log "On this computer: 1 done, 0 not")" -ge 1 ]' 60; say $? "and the step is done"; sleep 1; snap c2-after
seen 'Untitled.*Notepad'; [ $? = 1 ]; say $? "the window is really gone"
[ "$(log 'Permission')" = 0 ] && [ "$(log 'does not work')" = 0 ]; say $? "nobody had to answer a question that nobody could see"
grep 'ms for one picture' backgroundbuddy.log | sed 's/^/      /'
cp backgroundbuddy.log shortcuts.json "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
