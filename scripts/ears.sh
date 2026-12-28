#!/usr/bin/env bash
# The laptop's own ear, checked and put into a folder. Usage: scripts/ears.sh win|linux <folder>
#   vad.onnx      Silero VAD, MIT          is somebody speaking?
#   encoder.onnx, decoder.onnx, words.json Moonshine Tiny, MIT   the name, and roughly the words
#   onnxruntime   Microsoft, MIT
set -euo pipefail
kind=$1 out=$2 store=$HOME/bb-shared/ears/store; mkdir -p "$store" "$out"
ort=https://github.com/microsoft/onnxruntime/releases/download/v1.32.0
moon=https://huggingface.co/onnx-community/moonshine-tiny-ONNX/resolve/a6da1241cd305dcd64eab1edbd615f2bb9aabb95
get() { [ -s "$store/$1" ] || curl -sfL -m 300 -o "$store/$1" "$2"; echo "$3  $store/$1" | sha256sum --quiet -c -; }
get vad.onnx https://github.com/snakers4/silero-vad/raw/master/src/silero_vad/data/silero_vad.onnx f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31
get encoder.onnx $moon/onnx/encoder_model_int8.onnx 2981b85cfd6a4647ec37fe139e268cbc2c8a24102bf1fbb70dedeb7964995be8
get decoder.onnx $moon/onnx/decoder_model_merged_int8.onnx bd126e9e95c62b2236116f676f80877ddde488599631014149f92196cd8ae3a7
get words.json $moon/tokenizer.json 7b913404bdd039af4756783218af4440bc07fb7d6d8258d677e34f95b3ec416f
if [ "$kind" = win ]; then
  get ort-win.zip $ort/onnxruntime-win-x64-1.32.0.zip aaa1d04fcf86bd31e84b90bc0cbde80e632bd0720dcc5d8ba05c4fe45c09d127
  unzip -joq "$store/ort-win.zip" '*/lib/onnxruntime.dll' '*/LICENSE' '*/ThirdPartyNotices.txt' -d "$out"
else
  get ort-linux.tgz $ort/onnxruntime-linux-x64-1.32.0.tgz bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503
  tar xzf "$store/ort-linux.tgz" -O onnxruntime-linux-x64-1.32.0/lib/libonnxruntime.so.1.32.0 > "$out/libonnxruntime.so"
fi
cp "$store"/{vad.onnx,encoder.onnx,decoder.onnx,words.json} "$out/"
