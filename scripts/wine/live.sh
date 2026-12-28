#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# It takes the mouse and the keyboard over: clicks, types, scrolls, stops when he wants, and asks
# before Enter. What was written is read from the saved file. Prints PASS or FAIL.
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
took() { grep -c 'on this computer\|On this computer\|stopped:' backgroundbuddy.log; }
log() { grep -c "$1" backgroundbuddy.log; }

printf 'before: ' > notes.txt; wine notepad notes.txt >/dev/null 2>&1 & until_ 'seen "notes.*Notepad"' 200; sleep 1.5
xdotool mousemove 1200 900; sleep 0.3
say_it 200; snap l1-written
grep -q 'something to do on the screen' backgroundbuddy.log; say $? "the whole order goes to the screen" "$(tail -4 backgroundbuddy.log)"
grep -q 'On this computer: 1 done, 0 not' backgroundbuddy.log; say $? "it says that it is done" "$(tail -4 backgroundbuddy.log)"
xdotool key ctrl+s; sleep 1.2; grep -q 'hello from the screen' notes.txt; say $? "the words are in the saved file" "$(cat notes.txt)"
eval "$(xdotool getmouselocation --shell 2>/dev/null)"; [ "$X,$Y" != 1200,900 ]; say $? "the real mouse went there" "$X,$Y"
[ "$(log 'spoke for')" -ge 2 ]; say $? "it says so aloud: when it begins and when it is done" "$(grep -E 'spoke|voice' backgroundbuddy.log)"

# it would go on for ever: he takes the mouse, and then lets go of it
sleep 2; hold; until_ '[ "$(grep -c "look " backgroundbuddy.log)" -ge 3 ]' 150; sleep 0.8; snap l2-working
xdotool mousemove_relative 180 140; from=$(date +%s%N); until_ 'grep -q "it waits, he has taken the mouse" backgroundbuddy.log' 60; say $? "taking the mouse makes it wait" "$(tail -5 backgroundbuddy.log)"
echo "NOTE it waited $(( ($(date +%s%N) - from) / 1000000 )) ms after the mouse was moved"
n=$(log 'look '); for _ in 1 2 3 4 5 6; do xdotool mousemove_relative 15 5; sleep 0.4; done; snap l2-paused
[ "$(log 'look ')" -le $((n + 1)) ]; say $? "it does nothing while he has it"
until_ 'grep -q "it goes on, the mouse is free again" backgroundbuddy.log' 60; say $? "and goes on when he lets go" "$(tail -5 backgroundbuddy.log)"
# he says something about it with the key: it waits, and goes on with that
n=$(log 'look '); until_ "[ \"\$(grep -c 'look ' backgroundbuddy.log)\" -gt $((n + 1)) ]" 100; say $? "it works again"
hold; until_ 'grep -q "he changed the order while it was working" backgroundbuddy.log' 100; say $? "he can change the order while it works" "$(tail -6 backgroundbuddy.log)"
n=$(log 'look '); until_ "[ \"\$(grep -c 'look ' backgroundbuddy.log)\" -gt $n ]" 100; say $? "and it goes on with that"
sleep 0.8; xdotool key Escape
until_ 'grep -q "stopped: you pressed Escape" backgroundbuddy.log' 60; say $? "Escape stops it" "$(tail -5 backgroundbuddy.log)"
n=$(log 'look '); sleep 2.5; [ "$(log 'look ')" = "$n" ]; say $? "and it does nothing more"

# Enter may send something
sleep 2.6; hold; until_ 'grep -q "Asking before it is done" backgroundbuddy.log' 150; say $? "Enter waits for a yes" "$(tail -5 backgroundbuddy.log)"; sleep 2.6; snap l3-card
xdotool key ctrl+s; sleep 1; [ "$(wc -l < notes.txt)" = 0 ]; say $? "nothing was pressed before it" "$(cat -A notes.txt | head -3)"
hold; until_ 'grep -q "Answered with a word" backgroundbuddy.log' 60; sleep 1.5; snap l4-yes; xdotool key ctrl+s; sleep 1.2
[ "$(wc -l < notes.txt)" = 1 ]; say $? "saying yes presses it, and only once" "$(wc -l < notes.txt) lines, $(tail -4 backgroundbuddy.log)"
[ "$(calls buddy/runs)" = 0 ]; say $? "Hermes was not asked"
! grep -qiE 'hello|notes|notepad' backgroundbuddy.log; say $? "the log holds no words" "$(grep -iE 'hello|notes|notepad' backgroundbuddy.log | head -2)"
grep -E 'look |reading the names|tells nothing|too long' backgroundbuddy.log | head -8 | sed 's/^/NOTE /'
cp backgroundbuddy.log notes.txt "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
