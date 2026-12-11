#!/usr/bin/env python3
"""Card 319 slice 2b-b1 browser check: the Look-alikes stacked tiles. Each tile shows its Keep / Bin / Stays line with the file count of the
server's group, the stacked tile has the "2 identical files" pill, and after Keep the Bin holds exactly the files of the tiles marked Bin.
Real clicks, house targets only. Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card319-s2bb-tiles-input.py"""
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




def seed(s, tag):
    """One picture in three folders of ada's: the original, a lower-quality re-save of it at the same size, and the same re-save again. Returns names."""
    from PIL import Image
    s.sign_in("ada")
    api(s, "POST", "/api/photos/enable?folder=ada")
    big = jpg(7, (1800, 1200), 30000)
    im = Image.open(io.BytesIO(big))  # same size, saved again at lower quality: the only kind of copy the Bin may take
    b = io.BytesIO(); im.save(b, "JPEG", quality=60); small = b.getvalue()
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
    return None


def word(n):
    return f"{n} file" + ("" if n == 1 else "s")


def tile_words(s, gi, pi, key):
    # The tile's words are painted on the canvas (no DOM text, no clickable label): the app's test state
    # reports them from the same calls the tile draws with; the look:*:G:P target proves the tile drew them.
    try:
        return (look(s)["groups"][gi]["photos"][pi] or {}).get(key)
    except Exception:
        return None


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
    sg = server_group(s, tag)
    if not check(sg is not None, f"{b}: the server lists my group"):
        return
    pics = sg["photos"]
    # Order on screen = order in the snapshot = the server's.
    for _ in range(40):  # wheel until the first tile's verdict is on screen
        y = (tg(s).get(f"look:verdict:{gi}:0") or [0, 0])[1]
        if 100 < y < 700:
            break
        anchor = tg(s).get("look:group:0") or [640, 450]
        s.pg.mouse.move(float(anchor[0]), 450.0); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
    t = tg(s)
    bin_files = []
    seen_stack = 0
    n_checked = 0
    for pi, p in enumerate(pics):
        v = p["version"]
        n = v["files_total"]
        label = {"keep": "Keep", "bin": "Bin", "stay": "Stays"}[v["bucket"]]
        # A Bin tile counts only the files Keep sends (the server's per-file bucket bin; data review r1 M1).
        nv = sum(1 for f in v["files"] if f["bucket"] == "bin") if v["bucket"] == "bin" else n
        want = f"{label} · {word(nv)}"
        n_checked += 1
        got = tile_words(s, gi, pi, "verdict")
        check(f"look:verdict:{gi}:{pi}" in t and got == want, f"{b}: tile {pi} ({p['name']}) shows '{want}' (drawn: {got!r})")
        if v["bucket"] == "bin":
            bin_files += [f["name"] for f in v["files"] if f["bucket"] == "bin"]
        if n >= 2:
            seen_stack += 1
            pill = tile_words(s, gi, pi, "pill")
            check(f"look:stack:{gi}:{pi}" in t and pill == f"{n} identical files", f"{b}: tile {pi} stacked, pill '{n} identical files' (drawn: {pill!r})")
        else:
            check(f"look:stack:{gi}:{pi}" not in t and tile_words(s, gi, pi, "pill") is None, f"{b}: single-file tile {pi} has no stack")
        check(f"look:why:{gi}:{pi}" in t, f"{b}: tile {pi} has its Why line")
    check(n_checked >= 2 and seen_stack >= 1, f"{b}: compared {n_checked} tiles, {seen_stack} stacked")
    pills = [tile_words(s, gi, k, "pill") for k in range(len(pics))]
    check(any(p["version"]["files_total"] == 2 for p in pics) and "2 identical files" in pills, f"{b}: a tile says '2 identical files' (drawn: {pills})")
    check(sum(p["version"]["files_total"] for p in pics) == sg["files_n"], f"{b}: tile file counts add up to the group's {sg['files_n']} files")
    s.shot(f"c319s2bb-{b}-tiles")
    check(sorted(bin_files) == sorted([names["Small"], names["Again"]]), f"{b}: Bin tiles hold {sorted(bin_files)}")
    s.click_text(f"look:keep:{gi}")
    check(bool(s.wait_for(lambda: mine(s, tag)[0] is None, secs=15)), f"{b}: group gone after Keep")
    st, j = api(s, "GET", "/api/bin")
    in_bin = sorted(n for n in names.values() if n in json.dumps(j))
    check(in_bin == sorted(bin_files), f"{b}: the Bin holds exactly the Bin tiles' files {in_bin}")
    st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
    left = [p["name"] for p in j.get("photos", []) if p["name"].startswith(f"h{tag}-")]
    check(left == [names["Orig"]], f"{b}: only the Keep tile's file is left in Photos {left}")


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
