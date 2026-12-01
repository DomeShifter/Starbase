#!/usr/bin/env python3
"""Card 118 real input (NOT RUN YET: the verify helper runs and finishes it).

Settings > Folders, signed in as the OWNER, Chromium and Firefox, 1280x720 and 640 wide:
 1. The jump bar (targets settings:folders:jump:0..2) is shown at once, under the tabs, with
    "Your folders" highlighted (state folders.strip.section); no Back to top (strip.back_to_top false).
 2. Wheel-scroll the list: the highlight follows the section; Back to top (settings:folders:top) appears.
 3. Click jump:1: the "Server folders" title is fully visible right under the bar.
 4. Server folders: one row per folder (state folders.server_rows == number of folders the server
    was given; no "Add to" rows). Faces show 3 then +N (2 at 640); a folder nobody has shows
    "No one yet" and a filled Share… button.
 5. Click a row's Share… (settings:folders:server:row:<path>:share): the dialog opens
    (settings:folders:share:dialog). With more than 8 accounts the search box shows
    (settings:folders:share:search); type "an": state folders.picker.order narrows, count says "· N match".
 6. Tick someone (settings:folders:share:tick:<user>), set Can view (settings:folders:share:access:<user>),
    Done (settings:folders:share:done): snackbar "Sharing saved."; the row's faces include them;
    GET api/server-folders lists them as a viewer. Cancel changes nothing.
 7. A missing folder (rename its directory on the server) shows red "Missing. Put it back, or remove it."
    and Remove (…:remove). Remove: it leaves EVERY account (snackbar "Folder removed from everyone." + Undo);
    Undo gives each person back their old access (state folders.server_undo_from before Undo).
 8. Sign in as a non-owner: no jump bar, no Server folders, "Need a folder that isn't listed? Ask the
    owner of this server." under Photos folders (settings:folders:ask-owner).
Needs 12+ accounts for step 5 (seed them with testing/seed.py) and 2+ server folders (a /places mount).
"""
import sys

sys.exit("card 118: steps above are for the verify helper; build the clicks with starbase_ui.Session + the targets named")
