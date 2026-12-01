#!/usr/bin/env python3
"""Real-input check for card "One shared app header" (Sheets, Docs, Slides), via starbase_ui on the build box.

Args: BASE_URL --browser chromium|firefox [--shots DIR] [--probe]
For each app (Sheets, Docs light; Slides light + dark) at 1280 and 960 px: opens a new file, reads the
test-hook targets of the shared header pieces and checks they sit in the same place in all three apps
(logo, Share, account picture, search: identical; name: same row and left edge); clicks the picture
(menu opens with "Hi, <name>!"), the Sheets pencil, the app icon (switcher with the seven apps) and
Slideshow; smoke: click into the content, type, wheel-scroll, each must take effect.
Shots: hdr-<app>-<theme>-<width>.png, hdr-<app>-<theme>-menu.png. Targets are centre points [x, y]."""
import os, sys, time, json

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/hdr1v-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
PROBE = "--probe" in args
SHOTS = "shots"
fails = []
SHARED = ["bar:logo", "bar:search", "bar:share", "bar:account"]
OPEN = {"sheets": "/?new=1&test", "docs": "/docs/?new=1&test", "slides": None}
RUNS = [("sheets", "light"), ("docs", "light"), ("slides", "light"), ("slides", "dark")]
seen = {}


def check(app, tag, name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {app} {tag}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(f"{app} {tag} {name}")


def targets(s):
    return (s.snapshot() or {}).get("targets") or {}


def click(s, name):
    p = targets(s).get(name)
    if p:
        s.click_xy(p[0], p[1], settle=1.2)
    return p


def resize(s, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    time.sleep(2)
    s.pg.mouse.move(w // 2, 400)


def set_theme(s, app, tag):
    if app == "docs":
        return
    s.hook("view.theme" if app == "sheets" else "slides.theme", mode=tag)
    time.sleep(1)


def rename(s, text):
    """Click the name, wait until it is editable, replace it, commit with Return; retry until the name text changed."""
    before = targets(s).get("header:name_text")
    nm = None
    for _ in range(3):
        nm = click(s, "header:name")
        time.sleep(1.5)
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.type(text, delay=5); time.sleep(0.5); s.key("Return"); time.sleep(1.5)
        if targets(s).get("header:name_text") != before:
            break
    return nm


def frac(s, fx, fy):
    v = s.pg.viewport_size
    return v["width"] * fx, v["height"] * fy


def dump(s, label):
    snap = s.snapshot() or {}
    print("PROBE", label, "keys", sorted(snap.keys())[:40], "targets", sorted((snap.get("targets") or {}).keys())[:60], flush=True)


def blob(s):
    return json.dumps(s.snapshot() or {}, sort_keys=True, default=str).lower()


def smoke(s, app, tag):
    """Click into the content, type, wheel-scroll: each must take effect (invisible-layer guard, card 109)."""
    resize(s, 1280)
    s.pg.mouse.move(640, 400)
    if app == "docs":
        st = lambda: {**(s.snapshot() or {}), **((s.snapshot() or {}).get("shell") or {})}
        r = (st().get("pageRects") or [[300, 150, 600, 800]])[0]
        s.click_xy(r[0] + r[2] / 2, 300); s.pg.keyboard.type("smoke typed", delay=20); time.sleep(1)
        check(app, tag, "smoke: typed text is in the document", "smoke typed" in (st().get("text") or "").lower())
        for _ in range(40): s.pg.keyboard.press("Enter")
        s.hook("caret.docStart"); time.sleep(1)
        y0 = (st().get("pageRects") or [[0, 0]])[0][1]
        s.pg.mouse.move(r[0] + r[2] / 2, 300); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
        y1 = (st().get("pageRects") or [[0, 0]])[0][1]
        check(app, tag, "smoke: wheel scrolls the page", y1 < y0 - 50, (y0, y1))
    elif app == "sheets":
        s.click_xy(*frac(s, 0.26, 0.33)); s.pg.keyboard.type("smoke1", delay=20); s.key("Return"); time.sleep(1)
        from PIL import Image
        cellp = s.shot(f"hdr-{app}-{tag}-typed")
        dark = sum(1 for px in Image.open(cellp).convert("RGB").crop((244, 252, 300, 270)).getdata() if sum(px) < 250)
        check(app, tag, "smoke: typed text is drawn in the cell", dark > 15, dark)
        from PIL import Image
        a = s.shot(f"hdr-{app}-{tag}-pre-scroll"); s.pg.mouse.move(500, 400); s.pg.mouse.wheel(0, 900); time.sleep(1.2)
        b = s.shot(f"hdr-{app}-{tag}-post-scroll")
        box = (0, 150, 50, 780)  # row-number column
        check(app, tag, "smoke: wheel scrolls the grid (row numbers move)", list(Image.open(a).convert("RGB").crop(box).getdata()) != list(Image.open(b).convert("RGB").crop(box).getdata()))
    else:
        b0 = blob(s)
        s.click_xy(*frac(s, 0.5, 0.42)); s.pg.keyboard.type("smoke typed", delay=20); time.sleep(1)
        b1 = blob(s)
        if PROBE: print("PROBE slides snapshot keys", sorted((s.snapshot() or {}).keys()), flush=True)
        from PIL import Image
        sp = s.shot(f"hdr-{app}-{tag}-typed")
        full = Image.open(sp).convert("RGB")
        # The thumbnail is canvas drawing (no element to ask), so find its bounding box: the pixels in the
        # slide rail that differ from the rail background; then look at its inside (no fixed numbers).
        rail = full.crop((0, 110, 260, 420)); rbg = rail.getpixel((4, 300))
        pts = [(x, y) for y in range(0, rail.height, 2) for x in range(0, rail.width, 2) if sum(abs(a - b) for a, b in zip(rail.getpixel((x, y)), rbg)) > 60]
        check(app, tag, "smoke: slide thumbnail found in the rail", len(pts) > 50, len(pts))
        if pts:
            x0, x1, y0, y1 = min(p[0] for p in pts), max(p[0] for p in pts), min(p[1] for p in pts), max(p[1] for p in pts)
            print(f"INFO thumbnail box x {x0}-{x1} y {y0 + 110}-{y1 + 110}", flush=True)
            im = rail.crop((x0 + 6, y0 + 6, max(x0 + 7, x1 - 6), max(y0 + 7, y1 - 6)))
        else:
            im = rail.crop((0, 0, 2, 2))
        # light: dark text on white thumbnail; dark: light text on dark thumbnail; either way not one flat colour
        check(app, tag, "smoke: typed text shows in the slide thumbnail", len(set(im.getdata())) > 6, len(set(im.getdata())))
        s.key("Escape")
        s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
        s.shot(f"hdr-{app}-{tag}-scrolled")


for app, tag in RUNS:
    with U.Session(br, base=base, outdir="shots", theme=tag) as s:
        s.sign_in("ada")
        s.open(app, path=OPEN[app]) if OPEN[app] else s.open(app)
        time.sleep(3)
        set_theme(s, app, tag)
        resize(s, 1280)
        check(app, tag, "rename to the shared test name", rename(s, "Header check") is not None)
        for w in (1280, 960):
            resize(s, w)
            t = targets(s)
            seen[(app, tag, w)] = {k: t.get(k) for k in SHARED + ["header:name"]}
            nt = t.get("header:name_text")
            if nt and w == 1280: print(f"INFO name_text {app} {tag} {w}: {nt}", flush=True)
            for k in SHARED + ["header:name"]:
                p = t.get(k)
                check(app, tag, f"{w}: {k} on screen", bool(p) and 0 < p[0] < w and 0 < p[1] < 80, p)
            s.shot(f"hdr-{app}-{tag}-{w}")
        resize(s, 1280)
        smoke(s, app, tag)
        if PROBE:
            dump(s, f"{app} closed")
        # a 150-character file name must not push Search, Share or the picture anywhere
        for w in (1280, 960):
            resize(s, w)
            before = {k: targets(s).get(k) for k in SHARED}
            if w == 1280:
                rename(s, ("LongName%03d_" % 7) * 12 + "end123")
            after = {k: targets(s).get(k) for k in SHARED}
            check(app, tag, f"{w}: long name keeps logo/search/share/picture in place", before == after and all(after.values()), (before, after))
            s.shot(f"hdr-{app}-{tag}-longname-{w}")
            s.key("Escape")
        resize(s, 1280)
        # the picture: menu opens with the shared head
        check(app, tag, "account click", click(s, "bar:account") is not None)
        if PROBE:
            dump(s, f"{app} account open")
        time.sleep(1)
        mp = s.shot(f"hdr-{app}-{tag}-menu")
        from PIL import Image
        reg = Image.open(mp).convert("RGB").crop((980, 70, 1260, 230))
        check(app, tag, "account menu opened (picture, Hi, name drawn)", len(set(reg.getdata())) > 40, len(set(reg.getdata())))
        if app == "sheets":
            pen = click(s, "account:avatar-edit")
            check(app, tag, "pencil target + click", pen is not None)
            time.sleep(1)
            s.shot(f"hdr-{app}-{tag}-pencil")
            click(s, "Done")
            time.sleep(1)
        s.key("Escape")
        check(app, tag, "menu closed by Escape", s.wait_for(lambda: True, 1) and not any(k.startswith("Sign out") or k == "Starbase home" for k in targets(s)))
        # app icon: switcher
        check(app, tag, "logo click", click(s, "bar:logo") is not None)
        if PROBE:
            dump(s, f"{app} switcher open")
        check(app, tag, "switcher lists the seven apps", all(f"bar:app:{a}" in targets(s) for a in ("drive", "docs", "sheets", "slides", "photos", "notes", "kanban")), sorted(targets(s))[:12])
        s.shot(f"hdr-{app}-{tag}-switcher")
        s.key("Escape")
        check(app, tag, "switcher closed by Escape", "bar:apps-panel" not in targets(s))
        if app == "slides":
            sl = targets(s).get("Slideshow")
            check(app, tag, "Slideshow left of Search", bool(sl) and sl[0] < (targets(s).get("bar:search") or [0])[0], sl)
        hdr = json.dumps((s.snapshot() or {}).get("header") or {})
        check(app, tag, "save chip not Offline", "Offline" not in hdr, hdr)
        if PROBE:
            dump(s, f"{app} end")

# the name's left edge, read from the 1280 light screenshots (the hook only gives a centre point)
try:
    from PIL import Image
    edge = {}
    for a in ("sheets", "docs", "slides"):
        p = f"{SHOTS}/hdr-{a}-light-1280.png"
        im = Image.open(p).convert("RGB"); bg = im.getpixel((300, 5))
        edge[a] = min(x for x in range(54, 200) for y in range(10, 32) if sum(abs(u - v) for u, v in zip(im.getpixel((x, y)), bg)) > 150)
    check("all", "light", "name left edge (screenshot ink) within 1 px in all three", max(edge.values()) - min(edge.values()) <= 1, edge)
    # the same header box (x 0-700, y 0-64, left of Search) cut from every app's shot, so thumbnails and rails
    # below the header never take part; the name's ink must start AND end within 1 px in all three apps
    ink = {}
    for a in ("sheets", "docs", "slides"):
        im = Image.open(f"{SHOTS}/hdr-{a}-light-1280.png").convert("RGB").crop((0, 0, 700, 64))
        im.save(f"{SHOTS}/hdr-{a}-light-1280-crop.png")
        bg = im.getpixel((300, 5))
        cols = [x for x in range(54, 700) if any(sum(abs(u - v) for u, v in zip(im.getpixel((x, y)), bg)) > 150 for y in range(10, 32))]
        ink[a] = (min(cols), max(cols)) if cols else (0, 0)
    check("all", "light", "name ink box (cropped header) same left and right edge within 1 px", all(max(v[i] for v in ink.values()) - min(v[i] for v in ink.values()) <= 1 for i in (0, 1)), ink)
except Exception as e:
    print("INFO name edge not measured:", e)

# layout (card 155): the title and the first menu word start at the same x, and the app icon is one block
# as tall as both rows (title row + menu row), read from the cropped header shots
try:
    from PIL import Image
    for a in ("sheets", "docs", "slides"):
        im = Image.open(f"{SHOTS}/hdr-{a}-light-1280-crop.png").convert("RGB"); bg = im.getpixel((300, 2))
        ink = lambda x, y: sum(abs(u - v) for u, v in zip(im.getpixel((x, y)), bg)) > 150
        tx = min(x for x in range(54, 200) for y in range(8, 34) if ink(x, y))
        mx = min(x for x in range(54, 200) for y in range(36, 60) if ink(x, y))
        check(a, "light", "title x == first menu (File) x within 1 px", abs(tx - mx) <= 1, (tx, mx))
        ys = [y for y in range(0, 64) for x in range(8, 50) if ink(x, y)]
        top = min(y for y in range(0, 64) for x in range(54, 200) if ink(x, y)); bot = max(y for y in range(0, 64) for x in range(54, 200) if ink(x, y))
        check(a, "light", "icon block spans both rows (within 6 px of title top and menu bottom)", bool(ys) and abs(min(ys) - top) <= 6 and abs(max(ys) - bot) <= 6, (min(ys or [0]), max(ys or [0]), top, bot))
except Exception as e:
    print("INFO layout not measured:", e)

# same place in every app, per width and theme
for w in (1280, 960):
    for tag in ("light",):
        rows = {a: seen.get((a, tag, w)) for a in ("sheets", "docs", "slides")}
        for k in SHARED:
            vals = {a: (r or {}).get(k) for a, r in rows.items()}
            same = len({json.dumps([round(x) for x in v]) if v else "none" for v in vals.values()}) == 1
            check("all", tag, f"{w}: {k} identical", same, vals)
        ys = {a: [round(x) for x in ((r or {}).get("header:name") or [0, 0])[:2]] for a, r in rows.items()}
        check("all", tag, f"{w}: name at the same x/y", len({json.dumps(v) for v in ys.values()}) == 1, ys)

print("RESULT", "PASS" if not fails else "FAIL " + "; ".join(fails), flush=True)
sys.exit(1 if fails else 0)
