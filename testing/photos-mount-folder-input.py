#!/usr/bin/env python3
"""Real input for cards #146 + #145 (UNRUN skeleton by the build helper: the verify helper finishes and runs it).

Chromium + Firefox. Run:  python3 testing/photos-mount-folder-input.py --testn N
Needs an assigned folder "Media" for ada (as testing/folder-picker-many-places-input.py sets up mounts.json)
holding Images/<Sub> with a few seeded pictures (testing/seed.py; never invent fixtures).

Steps (real clicks, rects from the test hook targets):
 1. Settings > Folders > Photos folders > Add: the picker title reads "Choose a folder for Photos to show";
    the "Look in" drop-down lists Media (assigned folders) BEFORE "Starbase Drive" (snapshot account.folders.editor.places).
 2. Look in = Media, open Images, select <Sub>, press "Add <Sub>".
 3. The new row reads "Media › Images › <Sub>" and no row text contains "starbase-mounts"; no row shows "Can't use this folder".
 4. Open Photos; after the scan (poll up to 300 s) the pictures from <Sub> appear: count AFTER - BEFORE > 0.
 5. Drive sidebar/breadcrumb say "Starbase Drive" (never "My files"); Settings > Storage shows the grey line
    "Stored on the server in <data folder>/ada" (snapshot account.storageStored, target settings:storage:stored).
 6. Restore the Photos list at the end."""

import argparse
import json
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:photos"
SUB_MARK = "starbase-mounts/Media/Images/"  # a picture path inside the seeded subfolder


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        ed = lambda: state().get("editor") or {}  # noqa: E731
        # TODO(verify helper): open Settings > Folders, click f"{P}:add", then do steps 1-3 by real clicks
        # (rects from the hook targets), as in the docstring.
        places = ed().get("places") or []
        assert places and places[-1] == "Starbase Drive", places
        assert "starbase-mounts" not in s.pg.inner_text("body")
        # Step 4, server side (#146 root cause: a listed Photos folder was never switched on for the
        # scanner, so it stayed empty). The folder must be in the Photos list by now (step 2).
        api = lambda path: s.pg.evaluate("p => fetch(p, {credentials: 'same-origin'}).then(r => r.text())", path)  # noqa: E731
        listed = json.loads(api("/api/library-paths")).get("photos") or []
        sub = [e for e in listed if "/starbase-mounts/Media/Images/" in e.get("path", "")]
        assert sub and all(e.get("available") for e in sub), listed
        s.wait_for(lambda: SUB_MARK in api("/api/photos?all=1"), secs=300, every=5)
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-mount-folder"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-mount-folder", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
