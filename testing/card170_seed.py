#!/usr/bin/env python3
# Last updated: 2026-12-02T00:39:29Z
"""Seed for card170_tree_details.py (run with the Pillow venv: ~/.cache/starbase-venv/bin/python -I testing/card170_seed.py URL).
ada: Holidays (stack set: 40 mixed landscape/portrait/square/panorama pictures) > Lake (dates set, 24),
     "Scotland 2025" (empty); Photos enabled on Holidays (with subfolders).
bob: "Bob trip" (2 files), shared with ada as VIEWER -> ada sees it view-only, owner bob.
Holidays/Cornwall: 30 pictures on two days (18 + 12), for the Photos grid of frames 00/01.
Frames 07-14 of the full mockup set (card170-sidemenu/full):
  ada is the owner (frame 09), bob a family member (frame 10, own folders "Recipes" + "School").
  Frames 12 and 13 need real server mounts: not seedable here (see the note above main).
  Frames 07 (640 drawer scrolled to the end) and 14 (loading) need no data: card170_shots.py does them.
Run ONCE on a fresh test server: POST api/folders never reuses a folder, a second run makes "Holidays (2)" etc.
Prints the paths: holidays=, lake=, empty=, viewer=."""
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
    cornwall(a, hol)
    print(f"holidays={hol}\nlake={lake}\nempty={empty}\nviewer={v}")


# Frames 12 and 13 (an unreachable added folder, 11 added folders) are NOT seedable on a test server:
# an added Drive folder must lie outside My files, and the whole of an account's space IS My files
# (POST api/library-paths/drive answers 400 "This is already in Folders, inside My files."). Added
# folders are real server mounts (mounts.rs mount_table reads /proc/self/mountinfo), which the
# unprivileged test container cannot make. Those two frames are checked by the kittests instead.



def mk(c, parent, name):
    """Make a folder; one that is already there (a re-run) is fine."""
    try:
        return c.call("POST", "api/folders?" + q(path=parent, name=name)).get("path") or f"{parent}/{name}"
    except SystemExit:
        return f"{parent}/{name}"


def cornwall(a, hol):
    """Frames 00/01: a folder with many pictures per day (the fixture sets have one per day, so a
    grid of them shows one picture per date row: that was the seed, not a bug)."""
    f = mk(a, hol, "Cornwall")
    if len(a.call("GET", "api/photos?" + q(folder=f)).get("photos") or []) >= 30:
        return
    import datetime
    sizes = [(320, 240), (240, 320), (300, 300), (320, 213)]
    with tempfile.TemporaryDirectory() as d:
        for i in range(30):
            when = datetime.datetime(2019, 8, 17 + i // 18, 10, 0) + datetime.timedelta(minutes=i)
            w, h = sizes[i % 4]
            p = fixtures._save(fixtures._image(w, h, 400 + i, f"c{i + 1}"), f"{d}/cornwall-{i + 1:02d}.jpg",
                               exif=fixtures.exif_bytes(taken=when))
            with open(os.path.join(d, p), "rb") as fh:
                a.call("POST", "api/files?" + q(folder=f, name=p, as_is=1), fh.read(), "application/octet-stream")


if __name__ == "__main__":
    main()
