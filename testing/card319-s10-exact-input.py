#!/usr/bin/env python3
"""Card 319 v3 S10 browser check: Exact copies on the v3 answer, with real clicks, on a group of NINE copies.

Seeded in the run's own folders (ada): one picture saved byte-for-byte into 9 folders. The server's v3 answer:
the first copy is Keep, the other 8 are Bin. Checks, from the app's test state and house targets only:
  1. a tick box on every one of the 9 columns, the button reads "Keep 1 file, bin 8" and the tally [1, 8, 0];
  2. every column is inside the window at 1280, 960 and 600 px (wrap: nothing off-screen);
  3. a real click on one box (scrolled into view first) unticks it: tally [2, 7, 0], the body names it in `chosen`,
     and the bin list is exactly the other ticked columns' files;
  4. Keep: the Bin holds exactly those files, the toast says "Kept 2 files. Moved 7 files to the Bin.", and its Undo
     puts all of them back in Photos.
A seed or read error = INVALID (setup), never a FAIL of the product.

Run: SLOT=<slot> SB_CARD=319 starbase-browser-kit run s319s10 testing/card319-s10-exact-input.py
"""
import io
import json
import os
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}


def jpg(seed, size):
    from PIL import Image, ImageDraw
    import random
    r = random.Random(seed)
    img = Image.new("RGB", size, (r.randrange(256), r.randrange(256), r.randrange(256)))
    d = ImageDraw.Draw(img)
    for _ in range(40):
        x, y = r.randrange(size[0] - 120), r.randrange(size[1] - 90)
        d.ellipse([x, y, x + 110, y + 80], fill=(r.randrange(256), r.randrange(256), r.randrange(256)))
    b = io.BytesIO()
    img.save(b, "JPEG", quality=90)
    return b.getvalue()


def api(s, method, url, body=None, **kw):
    f = getattr(s.pg.request, method.lower())
    if body is not None:
        kw["data"] = json.dumps(body)
        kw["headers"] = {"content-type": "application/json"}
    r = f(s.base + url, **kw)
    try:
        return r.status, (r.json() if r.body() else {})
    except Exception:
        return r.status, {}


def tg(s):
    return s.snapshot("targets") or {}


def rect(r):
    """A target as (x, y, w, h); the hook gives a centre point (x, y) for some, so w and h are 0 then."""
    if isinstance(r, dict):
        return (r["x"], r["y"], r.get("w", r.get("width", 0)), r.get("h", r.get("height", 0)))
    r = list(r) + [0, 0]
    return tuple(r[:4])


def mine(s, tag):
    for i, g in enumerate((s.snapshot("home.photos.dups") or {}).get("exact") or []):
        if any(p["name"].startswith(f"s10{tag}-") for p in g["photos"]):
            return i, g
    return None, None


N = 9


def seed(s, tag):
    s.sign_in("ada")
    data = jpg(11, (1600, 1100))
    for i in range(N):
        st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique('S10 ' + str(i) + ' ' + tag))}")
        assert st in (200, 201), f"folder {i}: {st}"
        st, _ = api(s, "POST", f"/api/files?folder={quote(j['path'])}&name=s10{tag}-{i}.jpg&as_is=1", data=data,
                    headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {i}: {st}"
        time.sleep(1.1)  # distinct file times
    api(s, "POST", "/api/photos/enable?folder=ada")
    t0 = time.time()
    while time.time() - t0 < 600:
        st, j = api(s, "GET", "/api/photos/duplicates")
        for g in j.get("groups") or []:
            ph = g["photos"]
            if sum(p["name"].startswith(f"s10{tag}-") for p in ph) == N and all("v3" in p and p["v3"] for p in ph):
                return {p["id"]: p["name"] for p in ph}
        time.sleep(5)
    raise U.SetupError(f"no v3 exact group of {N} copies after 600 s")


def reveal(s, name):
    """Wheel the list until target `name` is on screen (never a guessed position)."""
    for _ in range(40):
        t = tg(s).get(name)
        if t is not None:
            _, y, _, h = rect(t)
            if 130 < y and y + h < 760:
                return True
        s.pg.mouse.move(640, 450)
        s.pg.mouse.wheel(0, 250 if (t is None or rect(t)[1] >= 130) else -250)
        time.sleep(0.4)
    return False


def click_visible(s, name):
    ok = reveal(s, name)
    if not ok:
        raise U.SetupError(f"could not scroll {name} into view")
    s.click_text(name)
    time.sleep(1)


def run(browser):
    wrong = []

    def check(ok, what):
        print(("PASS " if ok else "FAIL ") + f"[{browser}] {what}", flush=True)
        if not ok:
            wrong.append(what)
        return ok

    tag = f"{browser[:2]}{int(time.time()) % 1000000}"
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and open Exact copies"):
            names = seed(s, tag)
            s.pg.set_viewport_size({"width": 1280, "height": 900})
            s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
            s.click_text("photos:menu:view:duplicates"); time.sleep(2)
            assert s.wait_for(lambda: mine(s, tag)[0] is not None, secs=90), "my group is not listed on Exact copies"
            gi, g = mine(s, tag)
            assert len(g["photos"]) == N and g.get("button"), f"want {N} v3 columns, got {len(g['photos'])}, button {g.get('button')}"
        check(all(f"dups:tick:{gi}:{i}" in tg(s) or reveal(s, f"dups:tick:{gi}:{i}") for i in range(N)), f"a tick box on every one of the {N} columns")
        s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, -6000); time.sleep(1)
        _, g = mine(s, tag)
        check(g["button"] == "Keep 1 file, bin 8" and g["tally"] == [1, 8, 0], f"defaults: button {g['button']!r}, tally {g['tally']}")
        check(sum(p["ticked"] for p in g["photos"]) == 8 and g["photos"][0]["verdict"] == "Keep · 1 file", f"verdicts {[p['verdict'] for p in g['photos']][:3]}")
        s.shot(f"c319s10-{browser}-defaults")
        # Wrap: every column inside the window at three widths.
        for w in (1280, 960, 600):
            s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(2)
            s.pg.mouse.move(w / 2, 450); s.pg.mouse.wheel(0, -6000); time.sleep(1)
            t = tg(s)
            have = 0
            for i in range(N):
                k = f"dups:pic:{gi}:{i}"
                if k in t:
                    have += 1
                    x, _, pw, _ = rect(t[k])
                    if not (x >= 0 and x + pw <= w):
                        check(False, f"{w} px: column {i} is outside the window (x {x:.0f}, right {x + pw:.0f})")
            # Columns far down may not be drawn until scrolled to; walk the list and count every one.
            seen = set()
            for _ in range(40):
                t = tg(s)
                for i in range(N):
                    k = f"dups:pic:{gi}:{i}"
                    if k in t:
                        x, _, pw, _ = rect(t[k])
                        seen.add(i)
                        if not (x >= 0 and x + pw <= w):
                            check(False, f"{w} px: column {i} outside (x {x:.0f}, right {x + pw:.0f})")
                if len(seen) == N:
                    break
                s.pg.mouse.wheel(0, 300); time.sleep(0.4)
            check(len(seen) == N, f"{w} px: all {N} columns are drawn and inside the window ({len(seen)} seen)")
            s.shot(f"c319s10-{browser}-wrap-{w}")
        s.pg.set_viewport_size({"width": 1280, "height": 900}); time.sleep(2)
        s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, -6000); time.sleep(1)
        # One real click on the 4th column's box, scrolled into view first.
        click_visible(s, f"dups:tick:{gi}:3")
        _, g = mine(s, tag)
        body = g.get("keep_v3") or {}
        off = g["photos"][3]["id"]
        want = sorted(p["id"] for p in g["photos"] if p["ticked"])
        check(g["tally"] == [2, 7, 0] and g["button"] == "Keep 2 files, bin 7", f"one unticked: tally {g['tally']}, button {g['button']!r}")
        check(sorted(body.get("bin") or []) == want and len(want) == 7 and off not in want, f"the bin list is exactly the ticked columns' files ({len(want)})")
        check(body.get("chosen") == [off], f"the unticked column is in chosen: {body.get('chosen')}")
        s.shot(f"c319s10-{browser}-unticked")
        click_visible(s, f"dups:keep:{gi}")
        # The 2 kept copies are still the same picture twice, so the group stays, now with 2 columns.
        ok = s.wait_for(lambda: len((mine(s, tag)[1] or {}).get("photos") or []) == 2, secs=30)
        check(bool(ok), "after Keep the group holds exactly the 2 kept copies")
        kept = (s.snapshot("home.photos.dups.look") or {}).get("kept") or {}
        st, j = api(s, "GET", "/api/bin")
        txt = json.dumps(j)
        in_bin = sorted(n for i, n in names.items() if n in txt)
        check(in_bin == sorted(names[i] for i in want), f"the Bin holds exactly the 7 ticked files ({len(in_bin)})")
        check(str(kept.get("text", "")).startswith("Kept 2 files. Moved 7 files to the Bin."), f"toast {kept.get('text')!r}")
        undo = s.wait_for(lambda: tg(s).get("message:undo") or tg(s).get("message-bar:action"), secs=10)
        if check(bool(undo), "Undo offered"):
            s.click_text("message:undo" if "message:undo" in tg(s) else "message-bar:action"); time.sleep(3)
            back = s.wait_for(lambda: all(n in json.dumps(api(s, "GET", "/api/photos?folder=ada&sub=1")[1]) for n in names.values()), secs=60)
            check(bool(back), "Undo: all nine files are back in Photos")
    return wrong


def main():
    browsers = [os.environ["SBK_BROWSER"]] if os.environ.get("SBK_BROWSER") else ["chromium", "firefox"]
    wrong = []
    for b in browsers:
        wrong += run(b)
    if wrong:
        sys.exit(1)
    print("PASS all", flush=True)


if __name__ == "__main__":
    main()
