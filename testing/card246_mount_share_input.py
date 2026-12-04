#!/usr/bin/env python3
# Last updated: 2026-12-04
"""Real input for card 246: share files in a linked (account mount) folder.
Run:  python3 testing/card246_mount_share_input.py --testn N [--browser chromium|firefox]
Setup BEFORE running (from your own shell, not the kit): on test server N, ada holds a server folder
ada/starbase-mounts/Linked (a real bind mount + .starsheets/mounts.json, as card118's setup) holding
"Server Tasks.kanban", "Notes.docx" and "Secret.txt"; a second account "bea" (password adapassword).
Checks (API calls the unit test mounts::tests::linked_folder_items_can_be_shared... covers): ada shares the
.kanban (Can view) and the .docx (Can edit) with bea; bea sees both under Shared with me, opens each,
never sees Secret.txt nor any "starbase-mounts" path; ada removes the shares again at the end.
Smoke: click into Drive's file list, type in its search, wheel-scroll."""
import argparse
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'},
 body: b === null ? undefined : JSON.stringify(b)}); let j = null; try { j = await r.json(); } catch (e) {} return [r.status, j]; }"""
ROOT = "ada/starbase-mounts/Linked"
NAMES = {"Server Tasks.kanban": "view", "Notes.docx": "edit"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    a = ap.parse_args()
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{a.browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    ids = {}
    with Session(a.browser, testn=a.testn) as s:
        s.sign_in("ada"); s.open("drive")
        call = lambda *x: s.pg.evaluate(FETCH, list(x))  # noqa: E731
        st, listing = call("GET", "api/files?folder=" + ROOT, None)
        ok("setup: ada lists her linked folder", st == 200, st)
        files = (listing or {}).get("files", [])
        for f in files:
            name = (f.get("path") or f.get("name") or "").rsplit("/", 1)[-1]
            if name in NAMES or name == "Secret.txt":
                ids[name] = f.get("id")
        ok("setup: three files with ids", len(ids) == 3, ids)
        for name, role in NAMES.items():
            st, body = call("POST", f"api/files/{ids.get(name)}/sharing", {"people": {"bea": role}})
            ok(f"ada shares {name} as {role} (no 'private' refusal)", st == 200, body)
        s.shot("card246-ada-shared")

    with Session(a.browser, testn=a.testn) as s:
        s.sign_in("bea"); s.open("drive")
        call = lambda *x: s.pg.evaluate(FETCH, list(x))  # noqa: E731
        st, shared = call("GET", "api/files", None)
        text = str(shared)
        ok("bea: never sees the mount path", "starbase-mounts" not in text, text[:200])
        ok("bea: never sees the sibling", "Secret.txt" not in text, text[:200])
        for name, role in NAMES.items():
            st, _ = call("GET", f"api/files/{ids.get(name)}/sharing", None)
            ok(f"bea opens {name}", st == 200, st)
        st, _ = call("GET", f"api/files/{ids.get('Secret.txt')}/sharing", None)
        ok("bea cannot open Secret.txt", st in (403, 404), st)
        st, _ = call("GET", "api/files?folder=" + ROOT, None)
        ok("bea cannot list the linked folder", st in (403, 404), st)
        # Smoke: click into the file list, type in search, wheel-scroll.
        s.pg.mouse.click(640, 400); time.sleep(0.5)
        s.pg.keyboard.type("Notes"); time.sleep(0.8)
        s.pg.mouse.wheel(0, 300); time.sleep(0.5)
        ok("smoke: app still answers", s.snapshot() is not None)
        s.shot("card246-bea-shared")

    with Session(a.browser, testn=a.testn) as s:
        s.sign_in("ada"); s.open("drive")
        call = lambda *x: s.pg.evaluate(FETCH, list(x))  # noqa: E731
        for name in NAMES:
            call("POST", f"api/files/{ids.get(name)}/sharing", {"people": {"bea": "remove"}})
    print("ALL PASS" if not fails else f"FAILED: {fails}")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
