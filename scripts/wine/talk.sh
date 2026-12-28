#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# One key for everything: Ctrl and Win are held, or tapped, and the words say what is meant.
# Starts with the four keys of the old settings. Prints PASS or FAIL.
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

grep -q 'hotkeys: .*talk=Ctrl+Win' backgroundbuddy.log; say $? "the old settings now have the one key" "$(grep hotkeys: backgroundbuddy.log)"
: > one.txt; wine notepad one.txt >/dev/null 2>&1 & until_ 'seen ".*Notepad"' 200; sleep 1
pad=$(xdotool search --onlyvisible --name Notepad | tail -1); xdotool windowactivate --sync "$pad"; sleep 0.5
saved() { xdotool windowactivate --sync "$pad"; xdotool key ctrl+s; sleep 0.8; tr -d '\r' < one.txt; }
down() { xdotool keydown Control_L sleep 0.05 keydown Super_L; }
up() { xdotool keyup Super_L sleep 0.05 keyup Control_L; }
hold() { down; sleep 1.7; [ -n "${1:-}" ] && snap "$1"; up; }
meant() { grep 'meant as' backgroundbuddy.log | sed -n "$1p"; }

hold t1-listening; until_ 'grep -q "Dictated" backgroundbuddy.log' 60; sleep 0.6; snap t2-written
got=$(saved); [ "$got" = "Sounds good, see you there." ]; say $? "words are written down" "$got"
sleep 3; xdotool key ctrl+a; sleep 0.3
hold; until_ 'grep -q "Rewritten" backgroundbuddy.log' 60; sleep 0.8
got=$(saved); [ "$got" = "Short." ]; say $? "the same key changes a selection" "$got $(meant 2)"
sleep 3; n=$(xdotool search --onlyvisible --name '.*Notepad' | wc -l)
hold; until_ 'grep -q "Opened something" backgroundbuddy.log' 60; sleep 1.5
[ "$(xdotool search --onlyvisible --name '.*Notepad' | wc -l)" -gt "$n" ]; say $? "the same key opens an app" "$(meant 3)"
[ "$(calls buddy/runs)" = 0 ]; say $? "nobody was asked for that"
xdotool windowactivate --sync "$pad"; sleep 3
hold; until_ 'ls "$out"/image-*.png >/dev/null 2>&1' 60; sleep 1.5; snap t3-answer
ls "$out"/image-1.png >/dev/null 2>&1; say $? "the same key answers about the screen" "$(meant 4)"
echo "      the picture it sent: $(magick identify -format '%wx%h' "$out/image-1.png" 2>/dev/null)"
[ "$(ls "$out"/image-*.png 2>/dev/null | wc -l)" = 1 ]; say $? "a picture is sent only for that"
xdotool windowactivate --sync "$pad"; hold; until_ 'grep -q "Waiting for your approval" backgroundbuddy.log' 60; sleep 1.5; snap t4-card
grep -q '"input": "send a note saying hello."' "$out/calls.jsonl"; say $? "an order goes to the assistant, without its name" "$(meant 5)"
got=$(saved); [ "$got" = "Short." ]; say $? "and is not written down" "$got"

xdotool key ctrl+End; down; sleep 0.1; up; sleep 1.2; snap t5-free
[ "$(grep -c 'Dictated' backgroundbuddy.log)" = 1 ]; say $? "after a tap it goes on listening"
until_ '[ "$(grep -c Dictated backgroundbuddy.log)" = 2 ]' 100; sleep 0.6
got=$(saved); case "$got" in *"One more line."*) true;; *) false;; esac; say $? "and stops by itself when he stops" "$got"


# as on the owner's laptop: Ctrl stays down, Win is only tapped, and he talks
sleep 3; xdotool key ctrl+End; xdotool keydown Control_L sleep 0.05 keydown Super_L sleep 0.15 keyup Super_L; sleep 2.5; xdotool keyup Control_L
until_ '[ "$(grep -c Dictated backgroundbuddy.log)" = 3 ]' 100; sleep 0.6
got=$(saved); case "$got" in *"Said with Ctrl down."*) true;; *) false;; esac; say $? "Ctrl held and Win tapped is heard as well" "$got"
# let go after half a second, when the microphone has only just opened
sleep 3; xdotool key ctrl+End; down; sleep 0.62; up
until_ '[ "$(grep -c Dictated backgroundbuddy.log)" = 4 ]' 100; sleep 0.6
got=$(saved); case "$got" in *"Held for a blink."*) true;; *) false;; esac; say $? "a hold that was too short goes on listening" "$got"
! grep -q 'Too short' backgroundbuddy.log; say $? "nothing was thrown away as too short"

sleep 3; n=$(grep -c 'transcribed in' backgroundbuddy.log); b=$(saved)
down; sleep 0.8; xdotool keydown d; sleep 0.2; xdotool keyup d; up; sleep 2.5
grep -q 'it was a shortcut' backgroundbuddy.log; say $? "Ctrl+Win+D is left to Windows"
[ "$(grep -c 'transcribed in' backgroundbuddy.log)" = "$n" ]; say $? "nothing of that is sent anywhere"
[ "$(saved)" = "$b" ]; say $? "or written" "$(saved)"
! grep -qiE 'sounds good|polite|one more|blink' backgroundbuddy.log; say $? "the log holds no words"
cp backgroundbuddy.log one.txt "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
