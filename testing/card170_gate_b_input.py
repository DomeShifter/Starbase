"""Card 170 mockup-gate B (verify helper runs this; build helper did not).

Checks, Chromium + Firefox, 1280x800 unless said:
1. Drive: open a folder shared with you as "Can view": side menu New is greyed (target `drive:menu:new`
   disabled), hover shows "You can only view this folder...". Photos: same folder, Upload greyed
   (target `photos:menu:upload`).
2. Drive at 960x720: open an own folder: `<p>:share` rect width > 60 (the word "Share" shows).
   At 640x480 it is the round icon (width < 50).
3. Drive Bin (put 2 files in the Bin first): target `bin:meta` reads "2 items · Items in the Bin are
   deleted for good after 30 days."; `bin:empty` sits to its right on the same line (|dy| < 8).
4. Photos All photos: `photos:scope:count` reads "<N> pictures" and its centre y is within 8 px of
   the title row's next row (not a separate line under the grid bar); grid bar count is empty.
"""
import sys
sys.exit("not written to run yet: follow the steps above with starbase_ui (verify helper)")
