#!/usr/bin/env bash
# Every rehearsal of the Windows program, one after the other (about 25 minutes).
# Usage: scripts/wine/all.sh [shell talk open ...]
# Needs ~/bb-shared/cua/win (cua-driver.exe) and ~/bb-shared/film/down.mjpeg (scripts/wine/film.sh).
set -u
cd "$(dirname "$0")/../.."
export BB_CUA_DIR="${BB_CUA_DIR:-$HOME/bb-shared/cua/win}" BB_FILM="${BB_FILM:-$HOME/bb-shared/film/down.mjpeg}" BB_NAME="${BB_NAME:--all}"
bad=0
for t in ${@:-shell talk open typing keys card many desk live room sense hands camera}; do
  case $t in
    typing|many) r=$(timeout 590 bash "scripts/wine/$t-host.sh" 2>&1); code=$? ;;
    shell) r=$(timeout 590 bash scripts/wine/shell-host.sh 2>&1); code=$? ;;
    *) r=$(TEST=$t timeout 590 bash scripts/wine/shell-host.sh 2>&1); code=$? ;;
  esac
  pass=$(grep -c PASS <<<"$r"); fail=$(grep -c FAIL <<<"$r")
  # this one says "12 of 12 arrived"
  if [ $t = many ]; then read -r got of < <(sed -nE 's/.*: ([0-9]+) of ([0-9]+) arrived.*/\1 \2/p' <<<"$r"); pass=${got:-0}; fail=$(( ${of:-1} - ${got:-0} )); fi
  # nothing passed and nothing failed means that it did not run
  [ "$fail" = 0 ] && [ "$code" = 0 ] && [ "$pass" != 0 ] || bad=1
  echo "$t: $pass pass, $fail fail, exit $code"; grep FAIL <<<"$r"; [ "$pass$fail" = 00 ] && tail -6 <<<"$r"
done
[ $bad = 0 ] && echo "ALL GOOD" || echo "NOT GOOD"
exit $bad
