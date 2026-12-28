#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# Real keys, a real mouse, and Notepad in front. Prints PASS or FAIL.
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

press d; sleep 1.6; snap 02-listening
seen 'BackgroundBuddy glass'; say $? "the glass shows while he talks"
case "$(front)" in *Notepad*) true;; *) false;; esac; say $? "Notepad keeps the focus while the glass shows" "$(front)"
let_go d; until_ 'grep -q "Dictated" backgroundbuddy.log'; sleep 0.8; snap 03-done
grep -q 'Dictated: .*(checked)' backgroundbuddy.log; say $? "the words arrive in Notepad, and it checked"
case "$(front)" in *Notepad*) true;; *) false;; esac; say $? "Notepad still has the focus afterwards" "$(front)"
sleep 3.5; seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "the glass goes away by itself"

press a; sleep 1.4; let_go a; until_ 'grep -q "Waiting for your approval" backgroundbuddy.log'; sleep 2; snap 04-card
seen 'BackgroundBuddy glass'; say $? "the card shows"
case "$(front)" in *Notepad*) true;; *) false;; esac; say $? "a card does not take the focus" "$(front)"
at=$((212 * DPI / 96)) # where it is on the hidden Linux screen of the same size
xdotool mousemove $((W / 2 + 90 * DPI / 96)) "$at" sleep 0.4 click 1; sleep 0.9
[ "$(calls approval)" = 0 ]; say $? "a plain click sends no yes"
echo "      in front after the click: $(front)"
xdotool mousedown 1; sleep 0.45; snap 05-holding; sleep 0.8; xdotool mouseup 1; until_ '[ "$(calls approval)" -gt 0 ]' 30; sleep 0.5; snap 06-approved
[ "$(calls '"choice": "once"')" = 1 ]; say $? "holding sends exactly one yes"
case "$(front)" in *Notepad*) true;; *) false;; esac; say $? "pressing the card does not take the focus" "$(front)"
sleep 4

press s; sleep 1.6
xdotool mousemove 400 225 sleep 0.2 mousedown 1 sleep 0.2 mousemove 700 400 sleep 0.2 mousemove 1200 675 sleep 0.4; snap 07-marking; xdotool mouseup 1; sleep 0.4
let_go s; until_ 'ls "$out"/image-*.png >/dev/null 2>&1'; sleep 2; snap 08-answer
grep -q 'the glass is drawn' backgroundbuddy.log; say $? "the app sees that its glass is drawn" "$(grep 'the glass is' backgroundbuddy.log | tail -1)"
size=$(magick identify -format '%wx%h' "$out/image-1.png" 2>/dev/null); size=${size:-0x0}
w=${size%x*}; h=${size#*x}; [ $((w > 794 && w < 806 && h > 444 && h < 456)) = 1 ]; say $? "exactly the marked part is sent" "$size"

BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' timeout 20 wine backgroundbuddy.exe >/dev/null 2>&1; say $? "a second start only shows the first one"
[ "$(grep -c ' starting' backgroundbuddy.log)" = 1 ]; say $? "there is never a second one running"
! grep -qiE 'hello there|rehearsal|what is this' backgroundbuddy.log; say $? "the log holds no spoken word"
sleep 1; snap 09-end
cp backgroundbuddy.log "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
