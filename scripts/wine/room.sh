#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# It listens without a key. Real voices are played into the room, its own ear finds the name, and
# the rig's speech service and the real model do the rest. Prints PASS or FAIL.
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

BB_ROOM_FILE='Z:\tmp\app\now.wav' BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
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

log() { grep -c "$1" backgroundbuddy.log; }
play() { cp "$1.wav" now.part; mv now.part now.wav; until_ '[ ! -f now.wav ]' 60; }

until_ 'grep -q "listening without a key, it took" backgroundbuddy.log' 200; say $? "its own ear works in the Windows program" "$(tail -4 backgroundbuddy.log)"
wine notepad >/dev/null 2>&1 & until_ 'seen ".*Notepad"' 200; sleep 1
play tv; sleep 13; [ "$(calls transcribe)" = 0 ]; say $? "talk in the room leaves the laptop never" "$(calls transcribe) times"
[ "$(log 'Called')" = 0 ]; say $? "and is not taken for its name"

play order; until_ 'grep -q "Called by its name" backgroundbuddy.log' 100; say $? "it hears its name" "$(tail -4 backgroundbuddy.log)"; sleep 0.6; snap r1-called
until_ 'grep -q "the app was opened while he was still talking" backgroundbuddy.log' 60; say $? "it begins while he is still talking" "$(tail -5 backgroundbuddy.log)"
until_ 'grep -q "app: said\|said without a key" backgroundbuddy.log' 100
[ "$(grep -n 'opened while he was' backgroundbuddy.log | head -1 | cut -d: -f1)" -lt "$(grep -n 'said without a key' backgroundbuddy.log | head -1 | cut -d: -f1)" ]; say $? "before the end of the sentence"
until_ 'grep -q "app: On this computer" backgroundbuddy.log' 400; say $? "the order is carried out" "$(tail -6 backgroundbuddy.log)"; sleep 1.5; snap r2-written
grep -q 'On this computer: 1 done, 0 not' backgroundbuddy.log; say $? "and it says so" "$(tail -4 backgroundbuddy.log)"
sleep 3; snap r3-awake; grep -q 'app: Awake' backgroundbuddy.log; say $? "it stays awake"
xdotool mousemove 834 60; sleep 0.4; xdotool mousemove 838 52; sleep 0.8; xdotool click 1; sleep 1.5; snap r3-pill; grep -q 'app: Asleep' backgroundbuddy.log; [ $? = 1 ]; say $? "closing the answer does not put it to sleep"
a=$(calls transcribe); play love; until_ 'grep -q "not meant for it" backgroundbuddy.log' 150; say $? "what he says to somebody else is left alone" "$(tail -4 backgroundbuddy.log)"
[ "$(log 'app: On this computer')" = 1 ] && [ "$(calls buddy/runs)" = 0 ]; say $? "and nothing happens"
play ask; until_ 'grep -q "app: Answered" backgroundbuddy.log' 200; say $? "a question needs no name now" "$(tail -4 backgroundbuddy.log)"; sleep 1; snap r4-answer
play bye; until_ 'grep -q "app: Asleep" backgroundbuddy.log || [ "$(grep -c "said without" backgroundbuddy.log)" -ge 4 ]' 150; sleep 2; a=$(calls transcribe); play after; sleep 5
[ "$(calls transcribe)" = "$a" ]; say $? "after goodbye nothing goes out any more" "$(tail -4 backgroundbuddy.log)"
play alone; until_ '[ "$(grep -c "Called by its name" backgroundbuddy.log)" = 2 ]' 80; say $? "its name wakes it again" "$(tail -3 backgroundbuddy.log)"
! grep -qiE 'shopping|milk|love|bins|council' backgroundbuddy.log; say $? "the log holds no words" "$(grep -iE 'shopping|milk|love|bins' backgroundbuddy.log | head -2)"
grep -E 'look |said without|worked out|transcribed|meant as|Called|opened while|On this' backgroundbuddy.log | sed 's/^/NOTE /'
cp backgroundbuddy.log "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
