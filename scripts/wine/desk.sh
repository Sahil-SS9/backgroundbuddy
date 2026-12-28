#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# Orders for the windows, and a shortcut that he sets by voice. Real windows are put away,
# brought back, opened, scrolled and closed. Prints PASS or FAIL.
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

seq -f 'line %g of a long text' 400 > long.txt; seq -f 'another %g' 400 > two.txt
wine notepad long.txt >/dev/null 2>&1 & until_ 'seen "long.*Notepad"' 200; wine notepad two.txt >/dev/null 2>&1 & until_ 'seen "two.*Notepad"' 200; sleep 1
# With no window left, Openbox sometimes takes the keyboard, and then Wine hears no key at all.
# Windows has nothing like that: there the keys reach the program whatever is in front.
to_wine() {
  xprop -id "$(xdotool getwindowfocus 2>/dev/null)" _NET_WM_NAME 2>/dev/null | grep -q '"Openbox"' || return 0
  local w; for w in $(xdotool search --class explorer.exe 2>/dev/null); do xdotool windowfocus "$w" 2>/dev/null; sleep 0.2
    xprop -id "$(xdotool getwindowfocus 2>/dev/null)" _NET_WM_NAME 2>/dev/null | grep -q '"Openbox"' || return 0; done
}
hold() { to_wine; xdotool keydown Control_L sleep 0.05 keydown Super_L; sleep 1.7; xdotool keyup Super_L sleep 0.05 keyup Control_L; }
done_() { grep -c 'app: On this computer' backgroundbuddy.log; }
say_it() { n=$(done_); hold; until_ "[ \"\$(done_)\" -gt $n ]" "${1:-60}"; sleep 0.8; }
pads() { xdotool search --onlyvisible --name '.*Notepad' 2>/dev/null | wc -l; }
sleep 2; [ "$(pads)" = 2 ]; say $? "two windows are open" "$(pads)"
wine overlay.exe >/dev/null 2>&1 & until_ 'seen "Graphics Overlay"' 80; seen 'Tiny Helper'; say $? "and two that nobody sees and that do not minimise"

say_it; snap d1-away; [ "$(pads)" = 0 ]; say $? "minimise all my windows" "$(pads) left"
grep -q 'On this computer: 1 done, 0 not' backgroundbuddy.log; say $? "and it does not call that a failure" "$(grep 'On this computer' backgroundbuddy.log)"
[ "$(calls buddy/chat)" = 0 ]; say $? "no model was asked for that"
sleep 2.6; say_it; [ "$(pads)" = 2 ]; say $? "bring them back" "$(pads)"
xdotool windowactivate --sync "$(xdotool search --onlyvisible --name 'two.*Notepad' | tail -1)"; sleep 2.6
say_it; seen 'two.*Notepad'; [ $? = 1 ] && seen 'long.*Notepad'; say $? "minimise only this one"

sleep 2.6; n=$(grep -c 'shortcuts saved' backgroundbuddy.log); hold; until_ "[ \"\$(grep -c 'shortcuts saved' backgroundbuddy.log)\" -gt $n ]" 60; sleep 0.8; snap d2-saved
grep -q '"said": "work mode"' shortcuts.json; say $? "a shortcut is kept in the file"
[ "$(pads)" = 1 ]; say $? "and does nothing yet" "$(pads)"
sleep 6; say_it 200; snap d3-work
seen 'Untitled.*Notepad'; say $? "his phrase opens Notepad"; seen 'long.*Notepad'; [ $? = 1 ]; say $? "after everything else went away"
[ "$(calls buddy/runs)" = 0 ]; say $? "Hermes was not asked"
sleep 1; xdotool mousemove_relative 90 60; until_ 'grep -q "scrolling ended" backgroundbuddy.log' 40; grep -q 'scrolling ended.*mouse' backgroundbuddy.log; say $? "moving the mouse stops the scrolling" "$(grep 'scrolling ended' backgroundbuddy.log)"
sleep 2; say_it; seen 'Untitled.*Notepad'; [ $? = 1 ]; say $? "close this window"
! grep -qiE 'work mode|notepad' backgroundbuddy.log; say $? "the log holds no words" "$(grep -iE 'work mode|notepad' backgroundbuddy.log | head -2)"

# does it really turn the page? Only the numbers at the left differ from line to line
wine notepad long.txt >/dev/null 2>&1 & until_ 'seen "long.*Notepad"' 100; sleep 1.5; snap d4-top; say_it; sleep 4; snap d5-later
moved=$(magick "$out/d4-top.png" "$out/d5-later.png" -crop 200x560+4+100 +repage -metric AE -compare -format '%[distortion]' info: 2>/dev/null)
awk "BEGIN {exit !(${moved:-0} > 0.004)}"; say $? "the page really turns" "${moved:-nothing} of the picture changed"
cp backgroundbuddy.log shortcuts.json "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
