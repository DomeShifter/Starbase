#!/usr/bin/env python3
# Last updated: 2026-12-02T00:27:53Z
"""Seed for card170_tree_details.py (run with the Pillow venv: ~/.cache/starbase-venv/bin/python -I testing/card170_seed.py URL).
ada: Holidays (stack set: 40 mixed landscape/portrait/square/panorama pictures) > Lake (dates set, 24),
     "Scotland 2025" (empty); Photos enabled on Holidays (with subfolders).
bob: "Bob trip" (2 files), shared with ada as VIEWER -> ada sees it view-only, owner bob.
Frames 07-14 of the full mockup set (card170-sidemenu/full):
  ada is the owner (frame 09), bob a family member (frame 10, own folders "Recipes" + "School").
  ada has 11 added Drive/Photos folders (frame 13: 13 top-level rows with My files and Everyone's files,
  one long name cut with "..."), one of them "Music" deleted after adding -> "Can't reach this folder" (frame 12).
  Frames 07 (640 drawer scrolled to the end) and 14 (loading) need no data: card170_shots.py does them.
Prints the paths: holidays=, lake=, empty=, viewer=, added=, unreachable=."""
import os
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixtures  # noqa: E402
from seed import Client, q  # noqa: E402


def upload(c, folder, set_):
    with tempfile.TemporaryDirectory() as d:
        for p in fixtures.photos(d, set_):
            with open(os.path.join(d, os.path.basename(p)), "rb") as f:
                c.call("POST", "api/files?" + q(folder=folder, name=os.path.basename(p), as_is=1), f.read(), "application/octet-stream")


def main():
    url = sys.argv[1]
    a = Client(url)
    a.call("POST", "api/login", {"username": "ada", "password": "adapassword"})
    hol = a.call("POST", "api/folders?" + q(path="ada", name="Holidays")).get("path") or "ada/Holidays"
    lake = a.call("POST", "api/folders?" + q(path=hol, name="Lake")).get("path") or hol + "/Lake"
    empty = a.call("POST", "api/folders?" + q(path="ada", name="Scotland 2025")).get("path") or "ada/Scotland 2025"
    have = a.call("GET", "api/photos?" + q(folder=hol, sub=1)).get("photos") or []
    if len(have) < 64:  # a re-run does not upload twice
        upload(a, hol, "stack")
        upload(a, lake, "dates")
    a.call("POST", "api/photos/enable?" + q(folder=hol))
    t0 = time.time()
    while time.time() - t0 < 120:
        items = a.call("GET", "api/photos?" + q(folder=hol, sub=1)).get("photos") or []
        if len(items) >= 64 and all(i.get("state") not in ("pending", None) for i in items):
            break
        time.sleep(2)
    else:
        sys.exit(f"FAIL photos not indexed after 120 s ({len(items)} items)")
    b = Client(url)
    b.call("POST", "api/login", {"username": "bob", "password": "bobspassword"})
    v = b.call("POST", "api/folders?" + q(path="bob", name="Bob trip")).get("path") or "bob/Bob trip"
    for n in ("plan.txt", "list.txt"):
        b.call("POST", "api/files?" + q(folder=v, name=n, as_is=1), b"x", "application/octet-stream")
    b.call("POST", "api/folders/sharing?" + q(path=v), {"people": {"ada": "view"}})
    for n in ("Recipes", "School"):
        mk(b, "bob", n)
    added, gone = added_folders(a), None
    for f in added:
        if f.endswith("/Music"):
            a.call("DELETE", "api/folders?" + q(path=f))
            gone = f
    print(f"holidays={hol}\nlake={lake}\nempty={empty}\nviewer={v}\nadded={len(added)}\nunreachable={gone}")


ADDED = ["Family archive", "Camera uploads", "Uni", "Work", "Music", "Scans", "Recipes", "Garden",
         "A very long folder name that will not fit in the menu", "Car", "Old phone"]


def mk(c, parent, name):
    """Make a folder; one that is already there (a re-run) is fine."""
    try:
        return c.call("POST", "api/folders?" + q(path=parent, name=name)).get("path") or f"{parent}/{name}"
    except SystemExit:
        return f"{parent}/{name}"


def added_folders(a):
    """The 11 added folders of frame 13 (a re-run adds none twice); Uni gets subfolders to open."""
    have = {e.get("path") for e in (a.call("GET", "api/library-paths").get("drive") or [])}
    out = []
    for n in ADDED:
        f = mk(a, "ada", n)
        if f not in have and not (n == "Music" and any(h and h.endswith("/Music") for h in have)):
            a.call("POST", "api/library-paths/drive", {"path": f, "label": n})
            if n != "Music":
                a.call("POST", "api/library-paths/photos", {"path": f, "label": n})
        out.append(f)
    for sub in ("Year 1", "Year 2", "Dissertation"):
        mk(a, "ada/Uni", sub)
    return out


if __name__ == "__main__":
    main()
