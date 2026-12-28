#!/usr/bin/env bash
# A film for TEST=camera: somebody swipes down four times, with quiet in between.
# The clip is from the page of the IPN Hand dataset (CC BY 4.0); it is not kept in this project.
set -euo pipefail
to="$HOME/bb-shared/film"; mkdir -p "$to"; cd "$to"
curl -sfL -o c6.gif https://gibranbenitez.github.io/IPN_Hand/images/c6.gif
ffmpeg -v error -y -i c6.gif -vf "scale=640:480:force_original_aspect_ratio=increase,crop=640:480,fps=30,format=yuv420p,tpad=start_mode=clone:start_duration=2.2:stop_mode=clone:stop_duration=1.2" -an -c:v ffv1 one.mkv
for _ in 1 2 3 4; do echo "file one.mkv"; done > list.txt
ffmpeg -v error -y -f concat -safe 0 -i list.txt -c:v mjpeg -q:v 4 -an down.mjpeg
ls -l down.mjpeg
