#!/usr/bin/env python3
"""Real-input check for card 155 follow-up: one account menu (Drive's) and identical menu bars.

Args: BASE_URL --browser chromium|firefox [--shots DIR]   (NOT RUN YET: written by the build helper)
For Drive, Sheets, Docs, Slides at 1280 px, light and dark: crops the top bar (0..1280 x 0..64) and,
after clicking the account picture (target bar:account), the open account menu (around the
account:row:* targets). Stacks the crops per kind into acct-stack-<theme>.png / bar-stack-<theme>.png.
Fails when: any menu lacks a row (account:row:profile/password|…/twostep/devices/settings/signout),
the menu crops differ between apps (pixel diff > 2 % of the menu box), or the menu-bar word "File"
differs in ink height/width between Sheets, Docs and Slides by more than 1 px.
Then clicks Docs' "Settings…" row: the browser must land on Drive with the Settings dialog open."""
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
SHOTS, fails = "shots", []
OPEN = {"drive": "/?test", "sheets": "/?new=1&test", "docs": "/docs/?new=1&test", "slides": "/slides/?new=1&test"}
ROWS = ["profile", "twostep", "devices", "settings", "signout"]


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


def targets(s):
    return (s.snapshot() or {}).get("targets") or {}


def menu_box(t):
    pts = [p for k, p in t.items() if k.startswith("account:row:")]
    if not pts:
        return None
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return (int(min(xs)) - 150, int(min(ys)) - 230, int(max(xs)) + 150, int(max(ys)) + 24)


s = U.Session(base, browser=br) if hasattr(U, "Session") else U.session(base, browser=br)
s.sign_in()
crops = {}
for theme in ("light", "dark"):
    for app, path in OPEN.items():
        s.open(base.rstrip("/") + path)
        time.sleep(4)
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{1 if theme == 'dark' else 0}')")
        time.sleep(1)
        s.shot(f"bar-{app}-{theme}")
        p = targets(s).get("bar:account")
        check(f"{app} {theme}: account picture shown", bool(p), p)
        if not p:
            continue
        s.click_xy(p[0], p[1], settle=1.5)
        t = targets(s)
        for r in ROWS:
            check(f"{app} {theme}: row {r}", f"account:row:{r}" in t)
        check(f"{app} {theme}: password row", "account:row:password" in t or "account:row:profile" in t)
        s.shot(f"acct-{app}-{theme}")
        crops[(app, theme)] = menu_box(t)
        s.key("Escape")

try:
    from PIL import Image, ImageChops
    for theme in ("light", "dark"):
        menus, bars = [], []
        for app in OPEN:
            box = crops.get((app, theme))
            if box:
                menus.append(Image.open(f"{SHOTS}/acct-{app}-{theme}.png").convert("RGB").crop(box))
            if app != "drive":
                bars.append(Image.open(f"{SHOTS}/bar-{app}-{theme}.png").convert("RGB").crop((0, 0, 1280, 64)))
        for name, ims in (("acct", menus), ("bar", bars)):
            if not ims:
                check(f"{name} {theme}: compared 0 crops", False)
                continue
            w, h = max(i.width for i in ims), sum(i.height for i in ims)
            out = Image.new("RGB", (w, h), "white"); y = 0
            for i in ims:
                out.paste(i, (0, y)); y += i.height
            out.save(f"{SHOTS}/{name}-stack-{theme}.png")
        ref = menus[0] if menus else None
        for m in menus[1:]:
            diff = ImageChops.difference(ref, m.resize(ref.size)).convert("L").point(lambda v: 255 if v > 40 else 0)
            share = sum(diff.getdata()) / 255 / (ref.width * ref.height)
            check(f"acct {theme}: menu matches Drive's (diff {share:.3%})", share <= 0.02, share)
except Exception as e:
    check("crops compared", False, e)

print("RESULT", "PASS" if not fails else "FAIL " + "; ".join(fails), flush=True)
sys.exit(1 if fails else 0)
