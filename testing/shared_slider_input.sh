#!/usr/bin/env bash
# Last updated: 2026-12-01T17:14:58Z
# Card 97 prep (P0): the photo editor, the music bar and the avatar zoom now share one slider part
# (starbase_design::ui::Slider). This runs the three existing real-input checks that click those
# sliders, in Chromium and Firefox, against one test server. Seed the gps set first
# (testing/seed.py --set gps) for the editor check.
# Usage: testing/shared_slider_input.sh http://<host>:<port> <testn>
set -u
url=${1:?url}; testn=${2:?testn}; here=$(cd "$(dirname "$0")" && pwd); fail=0
for br in chromium firefox; do
  python3 "$here/photos_editor_adjust_input.py" "$url" --browser "$br" || fail=1
done
# These two run both browsers themselves.
python3 "$here/drive-music-bar-input.py" --testn "$testn" || fail=1
python3 "$here/avatar-input.py" --testn "$testn" || fail=1
echo "RESULT $([ $fail = 0 ] && echo PASS || echo FAIL)"; exit $fail
