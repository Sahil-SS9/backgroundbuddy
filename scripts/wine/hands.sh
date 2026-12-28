#!/usr/bin/env bash
# Inside the container: the real Windows program with Microsoft's real web view, under Wine.
# Cua Driver next to the program. Wine lacks what Cua reads windows with, so this only proves that
# it starts unseen, that he is told the truth when it cannot work, and that it ends with the
# program. That it fills in a form is proved on Linux (hands.rs, a_real_form) and on a real
# Windows. Prints PASS or FAIL.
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

BB_AUDIO_SLOW=${SLOW:-600} BB_AUDIO_FILE='Z:\tmp\app\voice.wav' wine backgroundbuddy.exe > "$out/app.log" 2>&1 &
until_ '[ "$(grep -c "ready after" backgroundbuddy.log 2>/dev/null)" = 3 ]' 400
[ "$(grep -c 'ready after' backgroundbuddy.log)" = 3 ]; say $? "all three windows open"
sleep 3; snap 01-main
seen BackgroundBuddy; say $? "the main window shows"
seen 'BackgroundBuddy glass'; [ $? = 1 ]; say $? "nothing floats while nothing happens"

hold() { xdotool keydown Control_L sleep 0.05 keydown Super_L; sleep 1.7; xdotool keyup Super_L sleep 0.05 keyup Control_L; }
log() { grep -c "$1" backgroundbuddy.log; }
# Wine shows a program under its whole command line
running() { local n=0 f; for f in /proc/[0-9]*/cmdline; do tr '\0' ' ' < "$f" 2>/dev/null | grep -qi 'cua-driver[a-z-]*\.exe' && n=$((n + 1)); done; echo $n; }
wine notepad >/dev/null 2>&1 & until_ 'seen "Untitled.*Notepad"' 200; sleep 2
[ "$(running)" = 0 ]; say $? "Cua does not run before it is needed"
before=$(xdotool search --onlyvisible --name '.*' 2>/dev/null | wc -l)
hold; until_ '[ "$(log "On this computer: 0 done, 1 not")" = 1 ]' 300; say $? "a window it cannot read is told as a failure" "$(tail -5 backgroundbuddy.log)"
[ "$(log 'Cua started')" = 1 ] && [ "$(running)" -ge 1 ]; say $? "Cua was started" "$(running) running: $(for f in /proc/[0-9]*/cmdline; do tr '\0' ' ' < "$f"; echo; done 2>/dev/null | grep -i cua | cut -c1-120)"; sleep 1; snap h1-told
xdotool search --onlyvisible --name '.*cua.*' >/dev/null 2>&1; [ $? = 1 ]; say $? "without a window of its own"
! grep -q 'Anna' backgroundbuddy.log; say $? "the log holds no words"
[ "$(calls buddy/runs)" = 0 ]; say $? "Hermes was not asked instead"
rm -f telemetry.txt; find /tmp -path '*cua*' -iname '*install*id*' 2>/dev/null | grep -q .; [ $? = 1 ]; say $? "it made no number for its statistics"
pkill -f backgroundbuddy.exe; until_ '[ "$(running)" = 0 ]' 50; say $? "it ends with the program" "$(running) left"
cp backgroundbuddy.log "$out/" 2>/dev/null; wineserver -k 2>/dev/null
exit $bad
