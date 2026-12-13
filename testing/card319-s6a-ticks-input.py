#!/usr/bin/env python3
"""Card 319 v3 S6a browser check: Look-alikes ticks, tally and the v3 Keep, with real clicks.

Seeded in the run's own folders (ada): one picture, and the same picture saved again at a lower
quality twice (an identical stack of 2). The server's v3 answer: the original is Keep, the stack is
Bin. Checks, from the app's test state and house targets only:
  1. every column has a tick box (the best copy too) and the button reads "Keep 1 file, bin 2";
  2. a real click on the stack's box unticks it: tally Keep 3 + Bin 0, button "Keep all 3 files",
     the v3 body names the stack in `chosen` and bins nothing; a second click ticks it again;
  3. the best copy is then the last kept column: a real click on its greyed box changes nothing;
  4. Keep: the Bin holds exactly the stack's 2 files, the toast says "Kept 1 file. Moved 2 files
     to the Bin.", and its Undo puts both back in Photos.
A seed or read error = INVALID (setup), never a FAIL of the product.

S7b adds a 360 px phase: the coloured fold button opens and closes the fold, everything stays inside the window,
and no tick changes.

Run: SLOT=<slot> SB_CARD=319 starbase-browser-kit run s319s6a testing/card319-s6a-ticks-input.py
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


def painted(s):
    return (s.snapshot("home.photos.dups.look") or {}).get("painted") or {}


def mine(s, tag):
    for i, g in enumerate((s.snapshot("home.photos.dups.look") or {}).get("groups") or []):
        if any(p["name"].startswith(f"s6a{tag}-") for p in g["photos"]):
            return i, g
    return None, None


def seed(s, tag):
    from PIL import Image
    s.sign_in("ada")
    big = jpg(7, (1800, 1200))
    b = io.BytesIO(); Image.open(io.BytesIO(big)).save(b, "JPEG", quality=60); small = b.getvalue()
    names = {}
    for role, data in (("orig", big), ("small", small), ("again", small)):
        st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique('S6a ' + role + ' ' + tag))}")
        assert st in (200, 201), f"folder {role}: {st}"
        names[role] = f"s6a{tag}-{role}.jpg"
        st, _ = api(s, "POST", f"/api/files?folder={quote(j['path'])}&name={names[role]}&as_is=1", data=data,
                    headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {role}: {st}"
    api(s, "POST", "/api/photos/enable?folder=ada")
    t0 = time.time()
    while time.time() - t0 < 600:
        st, j = api(s, "GET", "/api/photos/lookalikes?folder=ada")
        for g in j.get("groups") or []:
            if any(p["name"].startswith(f"s6a{tag}-") for p in g["photos"]) and g.get("files_n", 0) >= 3 and all("v3" in p for p in g["photos"]):
                return names
        time.sleep(5)
    raise U.SetupError("no v3 look-alike group of the three files after 600 s")


def run(browser):
    wrong = []

    def check(ok, what):
        print(("PASS " if ok else "FAIL ") + f"[{browser}] {what}", flush=True)
        if not ok:
            wrong.append(what)
        return ok

    tag = f"{browser[:2]}{int(time.time()) % 1000000}"
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        with U.setup_phase("seed and open Look-alikes"):
            names = seed(s, tag)
            s.pg.set_viewport_size({"width": 1280, "height": 900})
            s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
            s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
            tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
            assert tab, "no Look-alikes tab"
            s.click_text(tab)
            assert s.wait_for(lambda: mine(s, tag)[0] is not None, secs=60), "my group is not listed"
            gi, g = mine(s, tag)
            assert len(g["photos"]) == 2 and g.get("button"), f"want 2 v3 columns, got {[(p['name'], p['verdict']) for p in g['photos']]} button {g.get('button')}"
            best = next(i for i, p in enumerate(g["photos"]) if p["best"])
            stack = 1 - best
        t = tg(s)
        check(f"look:tick:{gi}:{best}" in t and f"look:tick:{gi}:{stack}" in t, "a tick box on both columns, the best copy's too")
        check(g["button"] == "Keep 1 file, bin 2" and g["tally"] == [1, 2, 0], f"defaults: button {g['button']!r}, tally {g['tally']}")
        s.shot(f"c319s6a-{browser}-defaults")
        # S7b: a narrow window fits one column, so the 2 versions fold behind the coloured button.
        # Every column and the button stay inside the window; open/close changes no tick.
        s.pg.set_viewport_size({"width": 360, "height": 900}); time.sleep(2)
        t = tg(s)
        btn = t.get(f"look:show-all:{gi}")
        if check(btn is not None, "360 px: the 'Show all 2 versions' button is there"):
            x, y, w, h = rect(btn)
            check(x >= 0 and x + w <= 360, f"360 px: the fold button is inside the window (x {x:.0f}, right {x + w:.0f}; a centre point when w is 0)")
            check(painted(s).get(f"show:{gi}") == "Show all 2 versions" and painted(s).get(f"shown:{gi}") == "1", f"folded: {painted(s).get(f'show:{gi}')!r}, {painted(s).get(f'shown:{gi}')!r} column")
            before = mine(s, tag)[1]
            s.shot(f"c319s7b-{browser}-fold-closed")
            s.click_text(f"look:show-all:{gi}"); time.sleep(1.5)
            opened = mine(s, tag)[1]
            check(painted(s).get(f"show:{gi}") == "Show fewer versions" and painted(s).get(f"shown:{gi}") == "2", f"open: {painted(s).get(f'show:{gi}')!r}, {painted(s).get(f'shown:{gi}')!r} columns")
            t = tg(s)
            for i in (0, 1):
                k = f"look:pic:{gi}:{i}"
                if check(k in t, f"open: column {i} is drawn"):
                    px, _, pw, _ = rect(t[k])
                    check(px >= 0 and px + pw <= 360, f"open: column {i} is inside the window (x {px:.0f}, right {px + pw:.0f})")
            check([p["ticked"] for p in opened["photos"]] == [p["ticked"] for p in before["photos"]] and opened["tally"] == before["tally"], f"open: no tick changed (tally {opened['tally']})")
            s.shot(f"c319s7b-{browser}-fold-open")
            s.click_text(f"look:show-all:{gi}"); time.sleep(1.5)
            closed = mine(s, tag)[1]
            check(painted(s).get(f"show:{gi}") == "Show all 2 versions" and closed["tally"] == before["tally"], "closed again, tally unchanged")
        s.pg.set_viewport_size({"width": 1280, "height": 900}); time.sleep(2)
        # The fold left the list scrolled (Keep sat at y -139 in Firefox): back to the top first.
        s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, -4000); time.sleep(1)
        s.click_text(f"look:tick:{gi}:{stack}"); time.sleep(1)
        _, g = mine(s, tag)
        body = g.get("keep_v3") or {}
        stack_ids = sorted(body.get("chosen") or [])
        check(g["tally"] == [3, 0, 0] and g["button"] == "Keep all 3 files", f"unticked: tally {g['tally']}, button {g['button']!r}")
        check(body.get("bin") == [] and len(stack_ids) == 2, f"unticked: bins nothing, the stack's 2 files in chosen {stack_ids}")
        s.click_text(f"look:tick:{gi}:{stack}"); time.sleep(1)
        s.click_text(f"look:tick:{gi}:{best}"); time.sleep(1)
        _, g = mine(s, tag)
        body = g.get("keep_v3") or {}
        check(not g["photos"][best]["ticked"] and g["tally"] == [1, 2, 0], f"greyed last box: a click changes nothing (tally {g['tally']})")
        check(sorted(body.get("bin") or []) == stack_ids and body.get("chosen") == [], f"Keep will bin exactly the stack {body.get('bin')}")
        s.shot(f"c319s6a-{browser}-greyed")
        print("keep target", tg(s).get(f"look:keep:{gi}"), flush=True)
        s.click_text(f"look:keep:{gi}")
        ok = s.wait_for(lambda: mine(s, tag)[0] is None, secs=20)
        if not ok:
            s.shot(f"c319s7b-{browser}-keep-stuck")
            print("after Keep: targets", sorted(k for k in tg(s) if "keep" in k or "confirm" in k or "dialog" in k), flush=True)
        check(bool(ok), "the group leaves after Keep")
        st, j = api(s, "GET", "/api/bin")
        in_bin = sorted(n for n in names.values() if n in json.dumps(j))
        check(in_bin == sorted([names["small"], names["again"]]), f"the Bin holds exactly the stack {in_bin}")
        kept = (s.snapshot("home.photos.dups.look") or {}).get("kept") or {}
        check(str(kept.get("text", "")).startswith("Kept 1 file. Moved 2 files to the Bin."), f"toast {kept.get('text')!r}")
        undo = s.wait_for(lambda: tg(s).get("message:undo") or tg(s).get("message-bar:action"), secs=10)
        if check(bool(undo), "Undo offered"):
            s.click_text("message:undo" if "message:undo" in tg(s) else "message-bar:action"); time.sleep(3)
            back = s.wait_for(lambda: all(n in json.dumps(api(s, "GET", "/api/photos?folder=ada&sub=1")[1]) for n in names.values()), secs=60)
            check(bool(back), "Undo: all three files are back in Photos")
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
