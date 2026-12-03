#!/usr/bin/env bash
# Card 202 real-input run: makes a 5 s VP9 test video on the build box (the browser box has no ffmpeg),
# then runs card202-compress-input.py through starbase-browser-kit with the video as its argument.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
. ~/.claude/tools/starbase-browser-kit
clip=$(sbk_ct105 "ffmpeg -v error -f lavfi -i testsrc=size=160x120:rate=15 -t 5 -c:v libvpx-vp9 -b:v 60k -f webm - | base64 -w0")
[ ${#clip} -gt 1000 ] || { echo "FAIL: no test video made" >&2; exit 1; }
exec ~/.claude/tools/starbase-browser-kit run card202 "$here/card202-compress-input.py" "$clip"
