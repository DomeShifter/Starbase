#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 133: extra folders are read lazily; Drive lists them under EXTRA FOLDERS.
NOT RUN YET (written by the build helper; the verify helper completes and runs it).
Run:  python3 testing/extra-folders-lazy-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Test server setup (as testing/backup-extra-folders-input.py): owner ada; make
 ada/starbase-mounts/Big with 50 folders "Set NN" x 1000 small files "rom NN-FFFF.bin" + "Read me.txt",
 and .starsheets/mounts.json {"<ada's mount_account key>": {"big": "ada/starbase-mounts/Big"}}.
Checks (real clicks through house targets, read rects from the &test hook):
 1. GET api/files as ada answers in < 1 s; snapshot extra_folders == ["ada/starbase-mounts/Big"].
 2. Target drive:extra_folders (heading "EXTRA FOLDERS") and drive:extra:Big are drawn in the left list.
 3. Click drive:extra:Big: view {"mine": "ada/starbase-mounts/Big"}, the list shows 50 folders + "Read me.txt";
    breadcrumb starts "Big" (not "My files > starbase-mounts").
 4. Double-click "Set 07": 1000 files listed; open "Read me.txt" from Big: the viewer shows "hello".
 5. Type "rom 33-0999" in drive:search while in Big: exactly 1 result; type "rom": results capped (snapshot lazy.capped true).
 6. Go to My files and search "rom": no extra-folder rows (search scope stays outside).
 7. Settings > My Files / Photos root choice still saves and Drive reloads (no regression).
 8. Smoke: click into the file list, type in search, wheel-scroll; all take effect. Chromium AND Firefox."""
import sys
sys.exit("not run yet: see the docstring (verify helper)")
