#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# The real model takes over the real Windows program. Not a pass or fail: look at the pictures.
#   TEST=real ROUNDS=2 WORDS='Open Notepad and write ...|Open ...' BB_LIVE_MODEL=http://host:8888/v1 scripts/wine/shell-host.sh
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

# the real model: each order, and a picture of what it led to
n=0; for _ in $(seq "${ROUNDS:-1}"); do n=$((n + 1)); sleep 2; say_it 500; snap "r$n"; done
grep -vE 'modifiers|microphone|MATCH|RELEASE' backgroundbuddy.log | tail -n +8 | sed 's/^/NOTE /'; cp backgroundbuddy.log "$out/"; wineserver -k 2>/dev/null; exit 0
