#!/usr/bin/env python3
"""Card 196 real input (UNRUN by the build helper; for the verify helper).

Run: ~/.claude/tools/starbase-browser-kit run card196 testing/card196-index-repair-input.py

Steps (Chromium, then Firefox):
 1. Seed a small library (testing/seed.py), turn Photos on for a folder, name one person, remove one AI tag.
 2. Make a copy: restart is not needed; POST a backup run, or wait for the scan thread (10 min idle).
    Quickest: on CT105, `curl -X POST .../api/backup/run` as the owner, then check that
    <cache>/index.good-1.sqlite exists and the server log has "Photos: index copy ... MB in ... ms (lock ... ms)".
 3. Stop the server, overwrite 4 KB in the middle of <cache>/index.sqlite
    (dd if=/dev/urandom of=index.sqlite bs=4096 seek=2 count=1 conv=notrunc), start it again.
 4. Log line: "the index was damaged; kept it as ... and repaired it from ...index.good-1.sqlite".
 5. Open Photos: the folder is still on, the named person keeps the name, the removed tag stays gone.
 6. The grid bar shows "Repaired from last night's copy" (test hook: photos snapshot "repaired";
    target "photos:bar-count"), with ", catching up on recent pictures" while pictures are re-read.
 7. Click a picture, type in search, wheel-scroll the grid: all still work.
"""
from starbase_browser import session  # noqa: F401  (kit API; fill in the clicks above)
