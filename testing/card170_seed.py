#!/usr/bin/env python3
# Last updated: 2026-12-01T19:00:13Z
"""Seed for card170_tree_details.py (run with the Pillow venv: ~/.cache/starbase-venv/bin/python -I testing/card170_seed.py URL).
ada: Holidays (stack set: 40 mixed landscape/portrait/square/panorama pictures) > Lake (dates set, 24),
     "Scotland 2025" (empty); Photos enabled on Holidays (with subfolders).
bob: "Bob trip" (2 text files + harbour.jpg) shared with ada (ada owns the server, so to her it is editable);
     ada: "Ada trip" shared with bob as VIEWER -> bob sees it view-only, owner ada.
Run ONCE per fresh test server (folder create is not idempotent: a re-run makes "Holidays (2)").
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


if __name__ == "__main__":
    main()
