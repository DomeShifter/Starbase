#!/usr/bin/env python3
"""Card 319 slice 2b-b2 browser check: a big Look-alikes group (7 versions: the original and six lower-quality re-saves of it at the same
size) in a narrow window. Only the tiles that fit are drawn, with "Show all 7 versions" and the line naming the rest; the best copy is
always among the shown tiles; "Show all" gives every version a tile and the button reads "Show fewer versions"; the header
"Keep best, bin N files" never changes; after Keep the Bin holds exactly N files. The words are the ones the app painted (its test state).
Real clicks, house targets only. Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card319-s2bb2-big-group-input.py"""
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




QUAL = (60, 55, 50, 45, 40, 35)


def seed(s, tag):
    """One picture in seven folders of ada's: the original and six re-saves of it at the same size and lower, different qualities."""
    from PIL import Image
    s.sign_in("ada")
    api(s, "POST", "/api/photos/enable?folder=ada")
    big = jpg(11, (1800, 1200), 30000)
    im = Image.open(io.BytesIO(big))
    files = [("Orig", big)]
    for q in QUAL:
        b = io.BytesIO(); im.save(b, "JPEG", quality=q); files.append((f"Q{q}", b.getvalue()))
    names = {}
    for role, data in files:
        st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique(role + ' ' + tag))}")
        assert st in (200, 201), f"folder {role}: {st}"
        names[role] = f"h{tag}-{role.lower()}.jpg"
        st, _ = api(s, "POST", f"/api/files?folder={quote(j['path'])}&name={names[role]}&as_is=1", data=data,
                    headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {role}: {st}"
    api(s, "POST", "/api/photos/enable?folder=ada")
    t0 = time.time()
    while time.time() - t0 < 300:
        st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
        rows = {p["name"]: p for p in (j.get("photos") or [])}
        if all(n in rows and rows[n]["state"] != "pending" for n in names.values()):
            break
        time.sleep(2)
    else:
        raise AssertionError(f"photo index did not read the files: {sorted(rows)}")
    t0 = time.time()
    while time.time() - t0 < 600:
        st, j = api(s, "GET", "/api/photos/lookalikes?folder=ada")
        for g in j.get("groups") or []:
            if sum(1 for p in g["photos"] if p["name"].startswith(f"h{tag}-")) >= 7:
                return names
        time.sleep(5)
    raise AssertionError(f"no look-alike group of the seven files after 600 s; groups {len(j.get('groups') or [])}")


def mine(s, tag):
    for i, g in enumerate(look(s).get("groups") or []):
        if sum(1 for p in g["photos"] if p["name"].startswith(f"h{tag}-")) >= 7:
            return i, g
    return None, None


def open_looks(s):
    s.pg.set_viewport_size({"width": 760, "height": 900})  # narrow: one row cannot hold seven tiles
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    if not check(bool(tab), "Look-alikes tab drawn"):
        return False
    s.click_text(tab); time.sleep(0.5)
    ok = s.wait_for(lambda: look(s).get("groups"), secs=60)
    time.sleep(2)
    return bool(ok)


def painted(s, key):
    return (look(s).get("painted") or {}).get(key)


def run(s, b, tag):
    names = seed(s, tag)
    if not open_looks(s):
        return
    gi, g = None, None
    t0 = time.time()
    while time.time() - t0 < 60 and gi is None:
        gi, g = mine(s, tag); time.sleep(1)
    if not check(gi is not None, f"{b}: my group is listed"):
        return
    n = len(g["photos"])
    check(n == 7, f"{b}: the group has {n} versions (want 7)")
    wanted_bin = sum(1 for p in g["photos"] if not p["best"])
    keep = f"Keep best, bin {wanted_bin} files"
    ok = s.wait_for(lambda: painted(s, f"show:{gi}"), secs=15)
    shown = int(painted(s, f"shown:{gi}") or 0)
    check(painted(s, f"show:{gi}") == f"Show all {n} versions", f"{b}: button says 'Show all {n} versions' (painted {painted(s, f'show:{gi}')!r})")
    check(f"look:show-all:{gi}" in tg(s), f"{b}: the button is on screen")
    check(1 <= shown < n, f"{b}: only the tiles that fit are drawn: {shown} of {n}")
    others = painted(s, f"others:{gi}") or ""
    check(others.startswith(f"Showing {shown} of {n} versions") and f"the other {n - shown}:" in others, f"{b}: the line names the rest: {others!r}")
    best = next(i for i, p in enumerate(g["photos"]) if p["best"])
    check(g["photos"][best]["name"] == names["Orig"], f"{b}: the best copy is the original ({g['photos'][best]['name']})")
    check(f"look:verdict:{gi}:{best}" in tg(s) or tile_best_drawn(s, gi, best), f"{b}: the best copy has a tile")
    h1 = painted(s, f"keep:{gi}")
    check(h1 == keep, f"{b}: header says {keep!r} (painted {h1!r})")
    s.shot(f"c319s2bb2-{b}-collapsed")
    s.click_text(f"look:show-all:{gi}")
    check(bool(s.wait_for(lambda: painted(s, f"show:{gi}") == "Show fewer versions", secs=15)), f"{b}: button reads 'Show fewer versions' ({painted(s, f'show:{gi}')!r})")
    check(painted(s, f"shown:{gi}") == str(n), f"{b}: every version has a tile ({painted(s, f'shown:{gi}')} of {n})")
    check(painted(s, f"others:{gi}") is None, f"{b}: no 'the other' line when all show")
    check(painted(s, f"keep:{gi}") == h1, f"{b}: header the same after: {painted(s, f'keep:{gi}')!r}")
    s.shot(f"c319s2bb2-{b}-all")
    for _ in range(40):  # the card is taller now and the page has scrolled: wheel back up until the Keep button is on screen
        y = (tg(s).get(f"look:keep:{gi}") or [0, -999])[1]
        if 290 < y < 800:  # the scroll area starts near y=275; a target above that is clipped
            break
        s.pg.mouse.move(400.0, 450.0); s.pg.mouse.wheel(0, -300); time.sleep(0.5)
    s.click_text(f"look:keep:{gi}")
    check(bool(s.wait_for(lambda: mine(s, tag)[0] is None, secs=20)), f"{b}: group gone after Keep")
    st, j = api(s, "GET", "/api/bin")
    txt = json.dumps(j)
    in_bin = sorted(x for x in names.values() if x in txt)
    check(len(in_bin) == wanted_bin and names["Orig"] not in in_bin, f"{b}: the Bin holds exactly {wanted_bin} files {in_bin}")
    st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
    left = [p["name"] for p in j.get("photos", []) if p["name"].startswith(f"h{tag}-")]
    check(left == [names["Orig"]], f"{b}: only the best copy is left in Photos {left}")


def tile_best_drawn(s, gi, pi):
    return any(k.endswith(f":{gi}:{pi}") for k in tg(s))


def main():
    from starbase_ui import Session
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with Session(b, outdir="shots", theme="dark") as s:
        s.pg.set_default_navigation_timeout(90000)
        run(s, b, f"{int(time.time()) % 1000000}")
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
