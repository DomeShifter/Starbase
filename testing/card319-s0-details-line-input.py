#!/usr/bin/env python3
"""Card 319 S0 browser check: the Look-alikes details line tells the truth about every copy. A mixed group (the best copy has date, place and
camera, its re-saves have none) must NOT say "Same date, place and camera on every copy"; an all-same group (re-saves keep the EXIF) must
(positive control). The line is painted text: read from the app's test state (groups[].summary).  Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card319-s2bb-tiles-input.py"""
import io
import json
import os
import re
import sys
import time
from urllib.parse import quote

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + str(what)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def jpg(seed, size, comment, date=None, gps=False, make=None):
    from PIL import Image, ImageDraw
    import random
    r = random.Random(seed)
    img = Image.new("RGB", size, (r.randrange(256), r.randrange(256), r.randrange(256)))
    d = ImageDraw.Draw(img)
    for _ in range(40):
        x, y = r.randrange(size[0] - 120), r.randrange(size[1] - 90)
        d.ellipse([x, y, x + 110, y + 80], fill=(r.randrange(256), r.randrange(256), r.randrange(256)))
    ex = Image.Exif()
    sub = {}
    if date:
        sub[0x9003] = date
    if sub:
        ex[0x8769] = sub
    if make:
        ex[0x010F], ex[0x0110] = make
    if gps:
        ex[0x8825] = {1: "N", 2: (51.0, 53.0, 7.0), 3: "W", 4: (1.0, 45.0, 17.0)}
    b = io.BytesIO()
    img.save(b, "JPEG", quality=90, exif=ex, comment=b"x" * comment)
    return b.getvalue()


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def look(s):
    try:
        return s.snapshot("home.photos.dups.look") or {}
    except Exception:
        return {}


def api(s, method, url, body=None, **kw):
    f = getattr(s.ctx.request, method.lower())
    if body is not None:
        kw["data"] = json.dumps(body)
        kw["headers"] = {"content-type": "application/json", **kw.get("headers", {})}
    r = f(s.base + url, **kw)
    try:
        j = r.json() if r.body() else {}
    except Exception:
        j = {}
    return r.status, j




def seed(s, tag, keep_exif, sd):
    """One picture in three folders of ada's: the original, a lower-quality re-save of it at the same size, and the same re-save again. Returns names."""
    from PIL import Image
    s.sign_in("ada")
    api(s, "POST", "/api/photos/enable?folder=ada")
    big = jpg(sd, (1800, 1200), 30000, date="2019:06:01 14:03:00", gps=True, make=("Canon", "EOS"))
    im = Image.open(io.BytesIO(big))  # same size, saved again at lower quality: the only kind of copy the Bin may take
    b = io.BytesIO(); im.save(b, "JPEG", quality=60, exif=(im.info.get("exif") if keep_exif else b"")); small = b.getvalue()
    names = {}
    for role, data in (("Orig", big), ("Small", small), ("Again", small)):
        st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique(role + ' ' + tag))}")
        assert st in (200, 201), f"folder {role}: {st}"
        names[role] = f"h{tag}-{role.lower()}.jpg"
        st, _ = api(s, "POST", f"/api/files?folder={quote(j['path'])}&name={names[role]}&as_is=1", data=data,
                    headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {role}: {st}"
    api(s, "POST", "/api/photos/enable?folder=ada")
    t0 = time.time()
    while time.time() - t0 < 300:  # like card 199: wait until the photo index has read all three
        st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
        rows = {p["name"]: p for p in (j.get("photos") or [])}
        if all(n in rows and rows[n]["state"] != "pending" for n in names.values()):
            break
        time.sleep(2)
    else:
        raise AssertionError(f"photo index did not read the three files: {sorted(rows)}")
    t0 = time.time()
    while time.time() - t0 < 600:
        st, j = api(s, "GET", "/api/photos/lookalikes?folder=ada")
        for g in j.get("groups") or []:
            # Two versions (the original; the smaller one with its identical re-save) but three files.
            if any(p["name"].startswith(f"h{tag}-") for p in g["photos"]) and g.get("files_n", 0) >= 3:
                return names
        time.sleep(5)
    raise AssertionError(f"no look-alike group of the three files after 600 s; index rows {[(n, r.get('state')) for n, r in rows.items()]}; groups {len(j.get('groups') or [])}")


def mine(s, tag):
    for i, g in enumerate(look(s).get("groups") or []):
        if any(p["name"].startswith(f"h{tag}-") for p in g["photos"]) and g.get("files_n", 3) >= 3:
            return i, g
    return None, None


def open_looks(s):
    s.pg.set_viewport_size({"width": 1280, "height": 900})
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    if not check(bool(tab), "Look-alikes tab drawn"):
        return False
    s.click_text(tab); time.sleep(0.5)
    ok = s.wait_for(lambda: look(s).get("groups"), secs=60)
    time.sleep(2)
    return bool(ok)


def server_group(s, tag):
    st, j = api(s, "GET", "/api/photos/lookalikes?folder=ada")
    for g in j.get("groups") or []:
        if any(p["name"].startswith(f"h{tag}-") for p in g["photos"]) and g.get("files_n", 0) >= 3:
            return g

def summary_of(s, tag):
    gi, g = mine(s, tag)
    return gi, (g or {}).get("summary")


def run_one(s, b, tag, keep_exif, sd):
    seed(s, tag, keep_exif, sd)
    if not open_looks(s):
        return None
    t0 = time.time()
    while time.time() - t0 < 60:
        gi, lines = summary_of(s, tag)
        if lines:
            return lines
        time.sleep(1)
    return None


def main():
    from starbase_ui import Session
    b = os.environ.get("SBK_BROWSER") or "chromium"
    n = int(time.time()) % 1000000
    with Session(b, outdir="shots", theme="dark") as s:
        s.pg.set_default_navigation_timeout(90000)
        same = run_one(s, b, f"{n}s", True, 11)
        print("same-group summary:", same, flush=True)
        check(bool(same) and any("Same date, place and camera on every copy" in x for x in same), f"{b}: all-same group says Same date, place and camera on every copy (positive control)")
        s.shot(f"c319s0-{b}-same")
        mixed = run_one(s, b, f"{n}m", False, 22)
        print("mixed-group summary:", mixed, flush=True)
        check(bool(mixed) and not any("Same date, place and camera" in x for x in mixed), f"{b}: mixed group does not say Same ...")
        check(bool(mixed) and any(("only" in x or "not recorded" in x) for x in mixed), f"{b}: mixed group names what is missing")
        s.shot(f"c319s0-{b}-mixed")
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
