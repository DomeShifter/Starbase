#!/usr/bin/env python3
"""Card #199 part 3 (PR-c): cropped and filtered copies show in Photos > Duplicates > Look-alikes.

UNRUN: written by the build helper for the verify helper. Needs PR #466 (the Look-alikes tab and
GET api/photos/lookalikes) merged, and a test server built with the `ml` feature (AI tags).

Steps (API, as the owner, then the screen):
  1. Seed a folder `crop199` with: scene.jpg (an original), scene-crop50.jpg (its middle, half the
     area cut), scene-bw.jpg (black and white), other.jpg (an unrelated look-alike scene: same
     colours and shapes, different picture). Enable Photos on the folder.
  2. POST api/photos/tags {"on": true}; wait until every picture has its AI tags (the progress
     line) and GET api/photos/lookalikes?folder=<user> shows no "still checking".
  3. Expect one group: scene.jpg with scene-crop50.jpg labelled "Cropped (about 50% cut)" (40-60
     accepted) and scene-bw.jpg labelled "Colours changed". other.jpg is in no group.
  4. Screen: Photos > Duplicates > Look-alikes tab shows that group with those labels; the edited
     copies are ticked for the Bin; unticking one works.
  5. AI tags off (POST api/photos/tags {"on": false}) on a fresh library: the same pictures give no
     Cropped / Colours changed group (only tier-1 copies, none here).
Usage (after #466): starbase-browser-kit run c199c testing/card199c-photos-crops-input.py
"""
import sys

if __name__ == "__main__":
    # The click part reuses card199-photos-lookalikes-input.py (PR #466): extend its seed() with the
    # pictures above (Pillow: crop the middle 70.7% of each side; ImageOps.grayscale for black and
    # white) and its open_looks()/look() helpers to read the labels from the test hook.
    sys.exit("not written yet: extend testing/card199-photos-lookalikes-input.py once PR #466 is merged (see the steps above)")
