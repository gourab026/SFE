#!/usr/bin/env bash
# Writes the media files the Fedora package tests preview, using ffmpeg:
#   scripts/fedora-samples.sh <directory>
set -euo pipefail

out=${1:?usage: fedora-samples.sh <directory>}
mkdir -p "$out"
video=(-f lavfi -i testsrc=duration=3:size=320x240:rate=15)
tone=(-f lavfi -i sine=frequency=440:duration=3)
ff() { ffmpeg -nostdin -v error -y "$@"; }

ff "${video[@]}" -frames:v 1 -update 1 "$out/a.png"
ff "${video[@]}" "${tone[@]}" -c:v libopenh264 -pix_fmt yuv420p -c:a aac -shortest "$out/h264.mp4"
ff "${video[@]}" "${tone[@]}" -c:v libvpx-vp9 -c:a libopus -shortest "$out/vp9.webm"
ff "${tone[@]}" -i "$out/a.png" -map 0 -map 1 -c:a libmp3lame -c:v copy \
    -disposition:v attached_pic "$out/a.mp3"
# Fedora's ffmpeg cannot encode HEVC either.
cp "$(dirname "$0")/testdata/hevc.mp4" "$out/hevc.mp4"
# One page with a filled square; poppler rebuilds the missing cross-reference table.
cat >"$out/a.pdf" <<'PDF'
%PDF-1.4
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R >> endobj
4 0 obj << /Length 24 >>
stream
0.2 g 40 40 120 120 re f
endstream
endobj
trailer << /Root 1 0 R >>
%%EOF
PDF
