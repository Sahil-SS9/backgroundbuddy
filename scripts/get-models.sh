#!/usr/bin/env bash
# Google's models for sounds, hands and faces (Apache 2.0), checked against what was tried out.
set -euo pipefail
to="$(cd "$(dirname "$0")/../app/ui" && pwd)/models"; mkdir -p "$to"
from=https://storage.googleapis.com/mediapipe-models
get() {
  [ -f "$to/$1" ] && echo "$3  $to/$1" | sha256sum --quiet -c - 2>/dev/null && return
  curl -sfL -o "$to/$1.new" "$from/$2"
  echo "$3  $to/$1.new" | sha256sum --quiet -c - && mv "$to/$1.new" "$to/$1"
}
get yamnet.tflite audio_classifier/yamnet/float32/1/yamnet.tflite 4d8b4a53282dc83ef04e3e7dbc4fbc98082e34e44ed798e16c3a0cdd4c584faf
get hand.task hand_landmarker/hand_landmarker/float16/1/hand_landmarker.task fbc2a30080c3c557093b5ddfc334698132eb341044ccee322ccf8bcf3607cde1
get face.task face_landmarker/face_landmarker/float16/1/face_landmarker.task 64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff
ls -l "$to"
