"""Card 191 real input (written by the build helper, NOT RUN yet): big libraries scroll smoothly.

Run with the browser kit, Chromium and Firefox:
    starbase-browser-kit run c191 testing/card191-big-libraries-input.py

Seed first (testing/seed.py): ~18,000 pictures in the claude account's library, an album of
~5,000 of them, and one Drive folder "Big191" holding 5,000 small files.

Checks (all from the test hook snapshot, never guessed positions):
1. Photos library: wheel-scroll down 40 times, drag the year strip; frame time (debug stats)
   stays under 16 ms; idle for 2 s: `photos.flat_builds` and the library layout do not change.
2. Album of 5,000 (flat grid): same; `flat_builds` grows by at most 1 per resize, 0 when idle.
   Resize the window: `flat_builds` +1 and the tiles fill the new width.
3. Delete one picture in the album: it disappears, the grid closes the gap (layout rebuilt).
4. Drive, folder Big191, List view: `drive_rows_drawn` < 60 while 5,000 rows exist; wheel to
   the bottom: the last file name is on screen. Click row 3, Shift+click row 9: 7 selected.
   Scroll down, Ctrl+click a far row: 8 selected. Same in Grid view (cards).
5. Type in Drive search "f01": results list, typing stays responsive (no frame over 16 ms).
6. Screenshots before/after at the same scroll positions look the same as on main.
"""
from starbase_browser import session  # noqa: F401  (kit helper; the verify helper fills the steps in)

raise SystemExit("card 191: steps above are for the verify helper; not written as code yet")
