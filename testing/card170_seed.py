#!/usr/bin/env python3
# Last updated: 2026-12-02T00:39:29Z
"""Seed for card170_tree_details.py (run with the Pillow venv: ~/.cache/starbase-venv/bin/python -I testing/card170_seed.py URL).
ada: Holidays (stack set: 40 mixed landscape/portrait/square/panorama pictures) > Lake (dates set, 24),
     "Scotland 2025" (empty); Photos enabled on Holidays (with subfolders).
bob: "Bob trip" (2 text files + harbour.jpg) shared with ada (ada owns the server, so to her it is editable);
     ada: "Ada trip" shared with bob as VIEWER -> bob sees it view-only, owner ada.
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
    if sys.argv[2:] == ["uni"]:
        return uni(a)
    hol = a.call("POST", "api/folders?" + q(path="ada", name="Holidays")).get("path") or "ada/Holidays"
    lake = a.call("POST", "api/folders?" + q(path=hol, name="Lake")).get("path") or hol + "/Lake"
    empty = a.call("POST", "api/folders?" + q(path="ada", name="Scotland 2025")).get("path") or "ada/Scotland 2025"
    have = a.call("GET", "api/photos?" + q(folder=hol, sub=1)).get("photos") or []
    if len(have) < 64:  # a re-run does not upload twice
        upload(a, hol, "stack")
        upload(a, lake, "dates")
    day = a.call("POST", "api/folders?" + q(path=hol, name="Same day")).get("path") or hol + "/Same day"
    upload(a, day, "oneday")  # 30 pictures of one day: full justified rows to measure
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
    import io
    from PIL import Image  # one picture of bob's own, so his shared folder is not "Empty" in Photos
    buf = io.BytesIO(); Image.new("RGB", (1200, 800), (40, 120, 170)).save(buf, "JPEG")
    b.call("POST", "api/files?" + q(folder=v, name="harbour.jpg", as_is=1), buf.getvalue(), "application/octet-stream")
    b.call("POST", "api/folders/sharing?" + q(path=v), {"people": {"ada": "view"}})
    for n in ("Recipes", "School"):
        mk(b, "bob", n)
    cornwall(a, hol)
    # Many top-level rows for ada (Find a folder, long name cut): bob shares 11 more folders, one with a long name.
    for n in [f"Shared {i:02d}" for i in range(1, 11)] + ["A very long folder name that will never fit in the side menu at all"]:
        sp = b.call("POST", "api/folders?" + q(path="bob", name=n)).get("path") or f"bob/{n}"
        b.call("POST", "api/folders/sharing?" + q(path=sp), {"people": {"ada": "edit"}})
    # ada's 3-deep folder with a picture (the Photos tree lists folders with pictures).
    c = a.call("POST", "api/folders?" + q(path="ada/Holidays", name="2019")).get("path") or "ada/Holidays/2019"
    c = a.call("POST", "api/folders?" + q(path=c, name="Cornwall")).get("path") or c + "/Cornwall"
    buf = io.BytesIO(); Image.new("RGB", (900, 1200), (170, 90, 40)).save(buf, "JPEG")
    a.call("POST", "api/files?" + q(folder=c, name="st-ives.jpg", as_is=1), buf.getvalue(), "application/octet-stream")
    # ada owns the server, so she may change every folder: the VIEW-ONLY case needs a plain user.
    # ada shares "Ada trip" with bob as viewer; the check signs in as bob for that part.
    av = a.call("POST", "api/folders?" + q(path="ada", name="Ada trip")).get("path") or "ada/Ada trip"
    for n in ("plan.txt", "list.txt"):
        a.call("POST", "api/files?" + q(folder=av, name=n, as_is=1), b"x", "application/octet-stream")
    a.call("POST", "api/folders/sharing?" + q(path=av), {"people": {"bob": "view"}})
    print(f"sameday={day}\nholidays={hol}\nlake={lake}\nempty={empty}\nviewer={av}")


# Frame 12 (an unreachable added folder) is NOT seedable on a test server: an added Drive folder must
# lie outside My files, and the whole of an account's space IS My files (POST api/library-paths/drive
# answers 400 "This is already in Folders, inside My files."). Added folders are real server mounts
# (mounts.rs mount_table reads /proc/self/mountinfo), which the unprivileged test container cannot make.
# card170_shots.py simulates it in the browser instead: it adds one to the Drive list reply and fails
# that folder's own listing, which is exactly what a share that stopped answering looks like to the app.
# Frame 13 (a folder deep in the tree open): uni() below; run `card170_seed.py URL uni` on a seeded server.


def uni(a):
    """Frame 13: My files > Uni > Year 1, Year 2 > Dissertation with 8 files (the mockup's rows). Re-runnable."""
    have = set(a.call("GET", "api/files").get("folders") or [])
    if "ada/Uni/Year 2/Dissertation" in have:
        print("uni=ada/Uni/Year 2/Dissertation (already there)")
        return
    u = "ada/Uni" if "ada/Uni" in have else mk(a, "ada", "Uni")
    if f"{u}/Year 1" not in have:
        mk(a, u, "Year 1")
    y2 = f"{u}/Year 2" if f"{u}/Year 2" in have else mk(a, u, "Year 2")
    d = mk(a, y2, "Dissertation")
    for n in ("P60 2026.pdf", "Expenses.xlsx", "Letter to HMRC.docx", "Receipt boiler.jpg", "Pension statement.pdf",
              "Mileage.xlsx", "Notes.docx", "Council tax.pdf"):
        a.call("POST", "api/files?" + q(folder=d, name=n, as_is=1), b"x", "application/octet-stream")
    print(f"uni={d}")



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
