#!/usr/bin/env python3
"""Card 116 step 1 real input: Settings > Folders > Server folders (owner).

Needs a test server whose data folder has a real mount at ada/starbase-mounts/<folder>
(e.g. `mount --bind <some dir with photos> <data>/ada/starbase-mounts/Media` as root on the box,
before the server starts). Then, as ada (owner), Chromium and Firefox:
 1. Settings > Folders: the Server folders section lists <folder> "For ada, not added yet".
 2. Click "Add to ada": the row becomes "In ada's folders" with Remove; snackbar "Folder added.".
 3. Photos > Add folder: the picker offers the new place; add two folders inside it.
 4. Server folders > Remove: snackbar "Folder removed." with Undo; Undo gives it back.
State: snapshot account.folders -> server (list), notes, server_undo.
"""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def check(browser, testn, folder):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive")
        path = f"ada/starbase-mounts/{folder}"
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        row = lambda: next((f for f in (state().get("server") or []) if f.get("path") == path), None)  # noqa: E731
        s.click_text("account:avatar")  # real clicks: the home screen has no `settings` hook
        s.click_text("Settings\u2026")
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: row() is not None, secs=15), f"{browser}: {path} not in Server folders (is it mounted?)"
        if row().get("given"):
            s.click_text(f"settings:folders:server:row:{path}:remove")
            assert s.wait_for(lambda: not row()["given"], secs=8), "remove (cleanup) failed"
        s.click_text(f"settings:folders:server:row:{path}:add")
        assert s.wait_for(lambda: row()["given"], secs=8), f"Add did not give the folder: {state()}"
        s.shot(f"{browser}-given")
        s.click_text(f"settings:folders:server:row:{path}:remove")
        assert s.wait_for(lambda: not row()["given"] and state().get("server_undo") == path, secs=8), "Remove/undo state"
        s.click_text("Undo")
        assert s.wait_for(lambda: row()["given"], secs=8), "Undo did not give it back"
        s.shot(f"{browser}-undone")
        print(f"{browser}: OK")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--folder", default="Media")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "server-folders"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-server-folders", env="set -o pipefail &&", shots_to=shots))
    sys.exit(0 if all(check(b, args.testn, args.folder) for b in ("chromium", "firefox")) else 1)
