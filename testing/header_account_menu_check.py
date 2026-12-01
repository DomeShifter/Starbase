#!/usr/bin/env python3
"""Real-input check for card 155 follow-up: one account menu (Drive's) and identical menu bars.

Args: BASE_URL --browser chromium|firefox [--shots DIR] [--width 1280]
Per theme (light, dark; a fresh Session per theme because Drive reads starbase_drive_dark before load):
  * Drive, Sheets, Docs, Slides: shot of the bar; click the account picture (target bar:account), every
    row target account:row:<key> must be there; crop the open menu (box around the row targets).
  * Stacks the menu crops (acct-stack-<theme>-<W>.png) and the top 64 px of Sheets/Docs/Slides
    (bar-stack-<theme>-<W>.png). Fails when a menu crop differs from Drive's by > 2 % of its pixels, or when
    the menu-bar word "File" (target menu:File) sits at a different y between Sheets, Docs and Slides.
  * Smoke per editor (1280 only): click the main content, type, wheel-scroll; each must change something.
Then (1280, light): Docs' Settings… row must land on Drive with Settings open; Slides' Sign out must
sign out in place (api/users no longer 200)."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/acct155-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
W = int(args[args.index("--width") + 1]) if "--width" in args else 1280
SHOTS, fails = "shots", []
APPS = ["drive", "sheets", "docs", "slides"]
ROWS = ["profile", "password", "twostep", "devices", "settings", "signout"]


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {W}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


def targets(s):
    return (s.snapshot() or {}).get("targets") or {}


def menu_box(t):
    pts = [p for k, p in t.items() if k.startswith("account:row:")]
    if not pts:
        return None
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return (max(0, int(min(xs)) - 136), max(0, int(min(ys)) - 90), min(W, int(max(xs)) + 136), int(max(ys)) + 16)  # inside the 280 px menu: no page behind


def img(name):
    from PIL import Image
    return Image.open(f"{SHOTS}/{name}.png").convert("RGB")


def changed(a, b, box):
    from PIL import ImageChops
    d = ImageChops.difference(img(a).crop(box), img(b).crop(box)).convert("L").point(lambda v: 255 if v > 30 else 0)
    return sum(d.getdata()) / 255


def content_point(s, app):
    """Middle of the main content: below the header (the lowest menu/bar/header target), inside the window."""
    t = targets(s)
    low = max([p[1] for k, p in t.items() if k.startswith(("menu:", "bar:", "header:"))] or [0])
    if low == 0:
        return None
    vw, vh = s.pg.evaluate("[innerWidth, innerHeight]")
    x = vw // 4 if app == "sheets" else vw // 2
    return (x, int(low + (vh - low) * (0.3 if app == "sheets" else 0.45)))


def smoke(s, app, theme):
    p = content_point(s, app)
    check(f"{app} {theme}: content point found", bool(p), p)
    if not p:
        return
    before = s.snapshot()
    s.click_xy(*p, settle=1)
    if app == "slides":
        s.click_xy(*p, settle=0.5)  # second click: into the box's text
    U.subprocess.run(["xdotool", "type", "--delay", "60", "smoke155"], check=True); time.sleep(0.8)
    if app == "sheets":
        s.key("Return", settle=1.5)
        s.key("Up", settle=1)  # back onto the typed cell: "cells" holds the selection's non-empty cells
    after = s.snapshot()
    s.shot(f"smoke-{app}-{theme}")
    if app == "sheets":
        ok = "smoke155" in str(after.get("cells") or after)
    elif app == "docs":
        ok = "smoke155" in (after.get("text") or "")
    else:
        ok = "smoke155" in str(after) or (after.get("documents") != before.get("documents"))
    check(f"{app} {theme}: typing reached the content", ok, str(after)[:300])
    s.key("Escape", settle=0.5)
    if app == "slides":  # at Fit one slide has nothing to scroll: zoom in twice first (toolbar "Zoom in")
        z = targets(s).get("Zoom in")
        check(f"slides {theme}: Zoom in button found", bool(z), sorted(targets(s))[:30])
        for _ in range(2 if z else 0):
            s.click_xy(*z, settle=0.8)
    s.shot(f"wh0-{app}-{theme}")
    s._at(*p)
    U.subprocess.run(["xdotool", "click", "--repeat", "10", "--delay", "60", "5"], check=True); time.sleep(1.5)
    s.shot(f"wh1-{app}-{theme}")
    vw, vh = s.pg.evaluate("[innerWidth, innerHeight]")
    n = changed(f"wh0-{app}-{theme}", f"wh1-{app}-{theme}", (0, 120, vw, vh))
    check(f"{app} {theme}: wheel scrolled the content ({int(n)} px changed)", n > 200, n)


crops, file_y = {}, {}
for theme in ("light", "dark"):
    s = U.Session(browser=br, base=base, theme=theme)
    s.pg.set_default_timeout(90000)  # Firefox screenshots on CT105 can take > 30 s
    s.sign_in()
    for app in APPS:
        s.open(app)
        s.pg.set_viewport_size({"width": W, "height": 800}); time.sleep(3)
        s.shot(f"bar-{app}-{theme}")
        t = targets(s)
        if app != "drive":
            f = t.get("menu:File")
            check(f"{app} {theme}: menu File shown", bool(f), sorted(t)[:25])
            if f:
                file_y[(app, theme)] = f[1]
        p = t.get("bar:account")
        check(f"{app} {theme}: account picture shown", bool(p), sorted(t)[:25])
        if not p:
            continue
        s.click_xy(p[0], p[1], settle=1.5)
        t = targets(s)
        for r in ROWS:
            check(f"{app} {theme}: row {r}", f"account:row:{r}" in t, sorted(k for k in t if k.startswith("account")))
        s.shot(f"acct-{app}-{theme}")
        crops[(app, theme)] = menu_box(t)
        s.key("Escape", settle=1)
        if app != "drive" and W == 1280:
            smoke(s, app, theme)
    s.close()

for th in ("light", "dark"):
    v = [file_y[(a, th)] for a in ("sheets", "docs", "slides") if (a, th) in file_y]
    check(f"menu File same y in Sheets/Docs/Slides {th}: {v}", len(v) == 3 and max(v) - min(v) <= 1, v)

try:
    from PIL import Image, ImageChops
    for theme in ("light", "dark"):
        menus = [(a, img(f"acct-{a}-{theme}").crop(crops[(a, theme)])) for a in APPS if crops.get((a, theme))]
        bars = [img(f"bar-{a}-{theme}").crop((0, 0, W, 64)) for a in APPS[1:]]
        for name, ims in (("acct", [m for _, m in menus]), ("bar", bars)):
            if len(ims) < (4 if name == "acct" else 3):
                check(f"{name} {theme}: only {len(ims)} crops to compare", False)
                continue
            w, h = max(i.width for i in ims), sum(i.height + 6 for i in ims)
            out = Image.new("RGB", (w, h), "red"); y = 0
            for i in ims:
                out.paste(i, (0, y)); y += i.height + 6
            out.save(f"{SHOTS}/{name}-stack-{theme}-{W}.png")
        for a, m in menus:  # NO SILENT PASS: a crop of one flat colour, or rows band with no ink, fails
            band = m.crop((10, m.height - 260, m.width // 2, m.height - 10)).convert("L")
            lo, hi = band.getextrema()
            check(f"acct {theme}: {a} crop shows the row labels (ink {lo}..{hi})", hi - lo > 80, (lo, hi))
        if menus and menus[0][0] == "drive":
            ref = menus[0][1]
            for a, m in menus[1:]:
                d = ImageChops.difference(ref, m.resize(ref.size)).convert("L").point(lambda v: 255 if v > 40 else 0)
                share = sum(d.getdata()) / 255 / (ref.width * ref.height)
                check(f"acct {theme}: {a} menu matches Drive's (diff {share:.3%})", share <= 0.02, share)
        else:
            check(f"acct {theme}: Drive menu missing", False)
except Exception as e:
    check("crops compared", False, repr(e))

if W == 1280:
    s = U.Session(browser=br, base=base, theme="light")
    s.pg.set_default_timeout(90000)
    s.sign_in()
    s.open("docs")
    p = targets(s).get("bar:account")
    check("docs: account picture for Settings", bool(p))
    if p:
        s.click_xy(*p, settle=1.5)
        r = targets(s).get("account:row:settings")
        check("docs: settings row", bool(r))
        if r:
            # Docs sends the browser to ../?account=settings, which drops "test" (no hook): put it back before
            # the page's own scripts run, so the hook exists and Drive still sees account=settings.
            s.ctx.add_init_script("if(location.search.includes('account=')&&!location.search.includes('test'))"
                                  "history.replaceState(null,'',location.pathname+location.search+'&test')")
            s.click_xy(*r, settle=2)
            s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(5)
            s.hookname = "starsheets"
            url = s.pg.url
            s.shot("docs-settings-in-drive")
            check(f"docs settings: landed on Drive ({url})", "/docs" not in url, url)
            check("docs settings: Settings dialog open in Drive (account.settingsDialog drawn)",
                  bool(s.wait_for(lambda: s.snapshot("account.settingsDialog"), 20)), s.snapshot("account"))
            check("docs settings: ?account= removed from the address", "account=" not in s.pg.url, s.pg.url)
    s.open("slides")
    p = targets(s).get("bar:account")
    check("slides: account picture for sign out", bool(p))
    if p:
        s.click_xy(*p, settle=1.5)
        r = targets(s).get("account:row:signout")
        check("slides: sign-out row", bool(r))
        if r:
            s.click_xy(*r, settle=4)
            s.shot("slides-signed-out")
            check("slides sign out: signed out (api/users not 200)",
                  s.ctx.request.get(s.base + "/api/users").status != 200)
    s.close()

print("RESULT", "PASS" if not fails else "FAIL " + "; ".join(fails), flush=True)
sys.exit(1 if fails else 0)
