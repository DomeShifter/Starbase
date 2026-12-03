#!/usr/bin/env python3
"""Seed for card209-date-rail-input.py (run with the Pillow venv: ~/.cache/starbase-venv/bin/python -I testing/card209_seed.py URL).
Creates (or recreates) the `claude` test account (password claudepassword) through the test owner ada, and gives it a
library shaped like James's 2005-2019 screenshot: busy 2012-2018 (40 a year), 2011 (20), 2019 (12), a few a year
2005-2009, and NO pictures in 2010 (one break mark). EXIF DateTimeOriginal spread over the months. Small pictures,
so indexing is quick. Waits until Photos has indexed every file."""
import datetime
import io
import os
import random
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import fixtures  # noqa: E402
from seed import Client, q  # noqa: E402

COUNTS = {2005: 2, 2006: 3, 2007: 2, 2008: 4, 2009: 3, 2011: 20, 2012: 40, 2013: 40, 2014: 40, 2015: 40, 2016: 40,
          2017: 40, 2018: 40, 2019: 12}
PW = "claudepassword"
# --longspan: a second account `claudeold` (password claudeoldpassword) with 3 pictures 1825, 1900 and 2025:
# two empty runs (1826-1899, 1901-2024), each must fold into ONE break mark, labels step to decades/centuries.
LONG = {1825: 1, 1900: 1, 2025: 1}  # 1725 asked for, but decode.rs rejects EXIF years < 1800 (falls back to the upload date)


def main():
    url = sys.argv[1]
    longspan = "--longspan" in sys.argv
    user, pw, counts = ("claudeold", "claudeoldpassword", LONG) if longspan else ("claude", PW, COUNTS)
    a = Client(url)
    a.call("POST", "api/login", {"username": "ada", "password": "adapassword"})
    try:
        a.call("DELETE", "api/users?" + q(username=user))
    except SystemExit:  # no claude account yet
        pass
    a.call("POST", "api/users", {"username": user, "name": "Claude", "password": pw})
    c = Client(url)
    c.call("POST", "api/login", {"username": user, "password": pw})
    lib = c.call("POST", "api/folders?" + q(path=user, name="Years")).get("path") or f"{user}/Years"
    rnd, n = random.Random(209), 0
    for year, k in counts.items():
        for i in range(k):
            taken = datetime.datetime(year, rnd.randint(1, 12), rnd.randint(1, 28), rnd.randint(8, 20), rnd.randint(0, 59))
            img = fixtures._image(48, 36 if i % 3 else 64, year * 100 + i, str(year))
            b = io.BytesIO()
            img.save(b, "JPEG", quality=80, exif=fixtures.exif_bytes(taken=taken))
            name = f"y{year}-{i:02d}.jpg"
            c.call("POST", "api/files?" + q(folder=lib, name=name, as_is=1), b.getvalue(), "application/octet-stream")
            n += 1
    c.call("POST", "api/photos/enable?" + q(folder=lib))
    t0 = time.time()
    while time.time() - t0 < 600:
        items = c.call("GET", "api/photos?" + q(folder=lib, sub=1)).get("photos") or []
        if len(items) >= n and all(i.get("state") not in ("pending", None) for i in items):
            break
        time.sleep(3)
    else:
        sys.exit(f"FAIL photos not indexed after 600 s ({len(items)}/{n})")
    print(f"library={lib} pictures={n} indexed in {time.time() - t0:.0f} s")


if __name__ == "__main__":
    main()
