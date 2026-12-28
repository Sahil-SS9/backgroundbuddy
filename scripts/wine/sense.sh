#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# A recorded click of the fingers sets off a shortcut, a key at the same moment does not, and a
# message is told. The model runs in the real web view. Prints PASS or FAIL.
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
cp -r /appexe/* /in/* /tmp/app/; cp /wine/click.wav /tmp/click.wav; : > /tmp/app/notices.txt; cd /tmp/app
say() { if [ "$1" = 0 ]; then echo "PASS  $2"; else echo "FAIL  $2${3:+ ($3)}"; bad=1; fi; }
snap() { import -window root "$out/$1.png"; }
front() { xdotool getwindowname "$(xdotool getactivewindow 2>/dev/null)" 2>/dev/null; }
calls() { grep -c "$1" "$out/calls.jsonl"; }
until_() { for _ in $(seq 1 "${2:-80}"); do eval "$1" && return 0; sleep 0.1; done; return 1; }
seen() { xdotool search --onlyvisible --name "^$1\$" >/dev/null 2>&1; }
press() { xdotool keydown Control_L keydown Alt_L keydown "$1"; }
let_go() { xdotool keyup "$1" keyup Alt_L keyup Control_L; }

export BB_AUDIO_SLOW=600 BB_AUDIO_FILE='Z:\tmp\app\voice.wav' BB_SHARP_FILE='Z:\tmp\app\sharp.wav' BB_NOTICES='Z:\tmp\app\notices.txt'
BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
until_ '[ "$(grep -c "ready after" backgroundbuddy.log 2>/dev/null)" = 3 ]' 400
[ "$(grep -c 'ready after' backgroundbuddy.log)" = 3 ]; say $? "all three windows open"
sleep 3; snap 01-main
seen BackgroundBuddy; say $? "the main window shows"
seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "nothing floats while nothing happens"

hold() { xdotool keydown Control_L sleep 0.05 keydown Super_L; sleep 1.7; xdotool keyup Super_L sleep 0.05 keyup Control_L; }
click() { cp /tmp/click.wav sharp.tmp; mv sharp.tmp sharp.wav; }
log() { grep -c "$1" backgroundbuddy.log; }
wine notepad >/dev/null 2>&1 & until_ 'seen "Untitled.*Notepad"' 200; sleep 1
click; sleep 3; [ "$(log 'heard:')" = 0 ] && [ -e sharp.wav ]; say $? "nothing listens before he switches it on"; rm -f sharp.wav

hold; until_ '[ "$(log "shortcuts saved")" -ge 1 ]' 60; sleep 1; snap s1-saved
[ "$(log 'page for sounds')" = 0 ] && [ "$(log 'window Sense')" = 0 ]; say $? "setting a shortcut does not switch it on"
at=$(xdotool search --onlyvisible --name 'BackgroundBuddy glass' | tail -1); [ -n "$at" ]; say $? "it offers to switch it on"
xdotool key Escape; pkill -f backgroundbuddy.exe; sleep 2; sed -i 's/"sounds": false/"sounds": true/; s/"messages": false/"messages": true/' shortcuts.json
wine backgroundbuddy.exe >> "$out/app.log" 2>&1 & until_ '[ "$(log "window Sense ready")" = 1 ]' 400; say $? "switched on, the hidden page opens"
sleep 12; seen 'BackgroundBuddy sense'; [ $? = 1 ]; say $? "and is not seen"
xdotool windowactivate --sync "$(xdotool search --onlyvisible --name 'Untitled.*Notepad' | tail -1)"; sleep 1
n=$(xdotool search --name '.*Notepad' | wc -l); t=$(date +%s%N); click
until_ '[ "$(log "heard: Snap")" -ge 1 ]' 100; say $? "a click of the fingers is heard" "$(grep -iE 'sound|sense|heard' backgroundbuddy.log | tail -3)"
until_ '[ "$(log "On this computer: 3 done, 0 not")" -ge 1 ]' 100; say $? "and does all three steps"; echo "      $(( ($(date +%s%N) - t) / 1000000 )) ms from the start of the recording"; sleep 1; snap s2-clicked
xdotool mousemove_relative 90 60; until_ 'grep -q "scrolling ended" backgroundbuddy.log' 40

sleep 2; n=$(log 'heard:'); click; for _ in $(seq 40); do xdotool key Shift_L; sleep 0.06; done; sleep 3
[ "$(log 'heard:')" = "$n" ]; say $? "the noise of a key is no click"

echo '1|Microsoft Teams|Tom|Lunch?' > notices.txt; sleep 4; [ "$(log 'Told him about')" = 0 ]; say $? "a message without a shortcut is not told"
sleep 1; pkill -f backgroundbuddy.exe; sleep 2
/usr/bin/env perl -0pi -e 's/"shortcuts": \[/"shortcuts": [\n{"when": {"message_from": "Anna"}, "do": ["tell_me"]},/' shortcuts.json
wine backgroundbuddy.exe >> "$out/app.log" 2>&1 & until_ '[ "$(log "window Glass ready")" = 3 ]' 400; sleep 5
printf '1|Microsoft Teams|Tom|Lunch?\n2|Microsoft Teams|Anna Smith|Are you coming tonight?\n' > notices.txt; t=$(date +%s%N)
until_ '[ "$(log "Told him about")" = 1 ]' 60; say $? "when Anna writes he is told"; echo "      after $(( ($(date +%s%N) - t) / 1000000 )) ms"; sleep 0.8; snap s3-anna
seen 'BackgroundBuddy glass'; say $? "in the glass"
! grep -qiE 'anna|lunch|tonight' backgroundbuddy.log; say $? "the log holds no names and no words"
cpu() { cat /proc/[0-9]*/stat 2>/dev/null | awk '$2 ~ /backgroundbuddy|msedgewebview/ {n += $14 + $15} END {print n}'; }
sleep 10; a=$(cpu); sleep 20; b=$(cpu); awk -v n=$((b - a)) 'BEGIN {printf "      in the background, sounds and messages on: %.1f%% of one processor (Wine, no graphics card)\n", n / 20}'
cp backgroundbuddy.log shortcuts.json "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
