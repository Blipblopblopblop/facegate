#!/bin/sh
# Download the face models from OpenCV Zoo and verify their SHA-256 hashes.
#   YuNet  (face detection)   MIT         https://github.com/opencv/opencv_zoo/tree/main/models/face_detection_yunet
#   SFace  (face recognition) Apache-2.0  https://github.com/opencv/opencv_zoo/tree/main/models/face_recognition_sface
# Usage: fetch-models.sh [destination-dir]   (default: ./models)
set -eu
dest="${1:-models}"
base="https://media.githubusercontent.com/media/opencv/opencv_zoo/main/models"
mkdir -p "$dest"
fetch() { # path sha256
    file="$dest/$(basename "$1")"
    if [ ! -f "$file" ] || ! echo "$2  $file" | sha256sum -c --status; then
        echo "Downloading $(basename "$1")"
        curl -fsSL --proto '=https' -o "$file.part" "$base/$1"
        mv "$file.part" "$file"
    fi
    echo "$2  $file" | sha256sum -c
}
fetch face_detection_yunet/face_detection_yunet_2023mar.onnx 8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4
fetch face_recognition_sface/face_recognition_sface_2021dec.onnx 0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79
