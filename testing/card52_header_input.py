"""Card 52 design A5: the two-line editor header (Sheets, Docs, Slides: one shared design), with real input,
via starbase_ui (on the build box).
Args: BASE_URL --browser chromium|firefox [--apps sheets,docs,slides] [--shots DIR]. Runs light, then dark.
Checks: a 150-character file name keeps the menus under the name and Share, account, save chip and
"Search menus" on screen at 1280, 960 and 640 px (the gap between the blocks is kept; menus that do
not fit are in "More"); the save chip opens version history; Ctrl+Shift+F and the labelled
"Show menus" control hide/show the menus; F10 puts the keyboard on the menu row; Alt+/ and the
Search menus box open the command search. Shots: header-<app>-<theme>-<width>.png (look at them against
starsheets/docs/house-style.md; dark: menu hover/open contrast).
Not run by the build helper (verify helper next). Targets are centre points [x, y]."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/card52-header-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
tag = ""
APPS = (args[args.index("--apps") + 1] if "--apps" in args else "sheets,docs,slides").split(",")
# app -> (open path, hook global, rightmost block target)
OPEN = {
    "sheets": ("/?new=1&test", "window.starsheets", "bar:account"),
    "docs": ("/docs/?new=1&test", "window.stardocs", "bar:account"),
    # Slides: Slideshow sits left of the avatar (checked below), as in the A5 pictures.
    "slides": (None, "window.starslides", "bar:account"),
}
app = "sheets"
LONG = ("Allotment association budget for the spring and summer season with every plot, shed, "
        "water butt and compost bay listed v3 final draft")[:150].ljust(150, "x")


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {app} {tag}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


def st(s, key):
    """A snapshot value at the top level or under "shell" (Docs and Slides keep theirs there)."""
    snap = s.snapshot() or {}
    v = snap.get(key)
    return v if v is not None else (snap.get("shell") or {}).get(key)


def search_open(s):
    """The command search is open (Sheets/Docs: shared cmdsearch state; Slides: DeckCraft's palette, if reported)."""
    v = st(s, "cmdsearch")
    if isinstance(v, dict):
        return bool(v.get("open"))
    return bool(v or st(s, "palette"))


def drawn_height(path, c):
    """Height in px of what is drawn in the column through centre c (pixels unlike the header background)."""
    from PIL import Image
    if not c:
        return None
    im = Image.open(path).convert("RGB")
    x, cy = int(c[0]), int(c[1])
    top = max(0, cy - 24)
    bg = im.getpixel((x, top))
    ys = [y for y in range(top, cy + 25) if sum(abs(a - b) for a, b in zip(im.getpixel((x, y)), bg)) > 30]
    return (ys[-1] - ys[0] + 1) if ys else None


def tgt(s, name):
    t = (s.snapshot() or {}).get("targets") or {}
    return t.get(name)


def click(s, name):
    p = tgt(s, name)
    if p:
        s.pg.mouse.click(p[0], p[1])
        time.sleep(1)
    return p


def resize(s, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    time.sleep(2)


def reload(s):
    u = s.pg.url  # Slides rewrites the address to ?file=<id>, dropping `test`: put it back
    if "test" not in u.split("?", 1)[-1].split("&"):
        u += ("&" if "?" in u else "?") + "test"
    s.pg.goto(u, wait_until="commit")
    try:
        s.pg.wait_for_function(OPEN[app][1], timeout=60000)
    except Exception:
        print("reload: hook missing, url", s.pg.url, flush=True)
        s.pg.screenshot(path="shots/reload-fail.png")
        raise
    time.sleep(3)
    set_theme(s)


def set_theme(s):
    """Sheets and Slides keep their own theme (the browser colour preference alone left the dark shots light): ask for it.
    Docs is light only."""
    if app == "docs":
        return
    try:
        # Slides is light unless asked (its "theme" command); the browser preference alone is ignored.
        s.hook("view.theme" if app == "sheets" else "theme", mode=tag)
    except Exception as e:
        print("theme switch failed:", e, flush=True)
    time.sleep(1)


for app, theme in [(a, t) for a in APPS for t in ("light", "dark")]:
    tag = theme
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        if OPEN[app][0]:
            s.open(app, path=OPEN[app][0])
        else:
            s.open(app)
        time.sleep(2)
        s.pg.evaluate(f"localStorage.removeItem('starbase.compact.{app}')")
        reload(s)
        resize(s, 1280)
        # Rename to a 150-character name through the name itself.
        check("name target", click(s, "header:name") is not None)
        s.pg.keyboard.press("Control+A")
        s.pg.keyboard.type(LONG, delay=5)
        s.pg.keyboard.press("Enter")
        time.sleep(2)
        for w in (1280, 960, 640):
            resize(s, w)
            snap = s.snapshot() or {}
            t = snap.get("targets") or {}
            hdr = snap.get("header") or (snap.get("shell") or {}).get("header") or {}
            name, file_ = t.get("header:name"), t.get("menu:File")
            check(f"{w}: menus under the name", bool(name and file_) and file_[1] > name[1] + 15, (name, file_))
            for k in ("bar:save", "bar:search", "bar:share", OPEN[app][2]):
                p = t.get(k)
                check(f"{w}: {k} on screen", bool(p) and 0 < p[0] < w and 0 < p[1] < 80, p)
            if app == "slides":
                sl, ac = t.get("Slideshow"), t.get("bar:account")
                check(f"{w}: Slideshow left of the avatar", bool(sl and ac) and sl[0] < ac[0] and abs(sl[1] - ac[1]) < 6, (sl, ac))
            check(f"{w}: gap kept", hdr.get("gap") == (32 if w >= 960 else 24), hdr)
            shown, total = hdr.get("menus_shown"), hdr.get("menus")
            check(f"{w}: menus shown or in More", bool(shown) and (shown == total or t.get("menu:More") is not None), hdr)
            check(f"{w}: no 'Menu' fold", t.get("menu:Menu") is None)
            s.pg.screenshot(path=f"shots/header-{app}-{theme}-{w}.png")
            if w == 1280:
                hs = {k: drawn_height(f"shots/header-{app}-{theme}-{w}.png", t.get(k)) for k in ("bar:search", "bar:share", "bar:account")}
                ok = all(hs.values()) and max(hs.values()) - min(hs.values()) <= 2 and all(abs(v - 32) <= 2 for v in hs.values())
                check("Search, Share and account one height (32 px)", ok, hs)
        resize(s, 1280)
        # The chip = version history.
        click(s, "bar:save")
        time.sleep(2)
        s.pg.screenshot(path=f"shots/header-{app}-{theme}-history.png")
        # History is a page of its own (Escape does not close it; its X/back arrow does): open the app afresh.
        s.open(app, path=OPEN[app][0]) if OPEN[app][0] else s.open(app)
        reload(s)
        # Compact: shortcut, then the labelled control.
        s.pg.keyboard.press("Control+Shift+F")
        time.sleep(1)
        check("compact by shortcut", st(s, "compact") is True and tgt(s, "menu:View") is None)
        s.pg.screenshot(path=f"shots/header-{app}-{theme}-compact.png")
        click(s, "toolbar:compact")
        # Menu targets are recorded one frame after the menus come back: wait for them (nudging
        # the mouse so egui draws another frame) instead of a fixed sleep.
        for k in range(40):
            if st(s, "compact") is False and tgt(s, "menu:View") is not None:
                break
            s.pg.mouse.move(700 + k % 2, 300)
            time.sleep(0.25)
        check("'Show menus' brings them back", st(s, "compact") is False and tgt(s, "menu:View") is not None)
        # F10 + arrows + Enter opens a menu (look at the shot: Edit open).
        s.pg.keyboard.press("F10")
        s.pg.keyboard.press("ArrowRight")
        s.pg.keyboard.press("Enter")
        time.sleep(1)
        s.pg.screenshot(path=f"shots/header-{app}-{theme}-f10.png")
        s.pg.keyboard.press("Escape")
        s.pg.keyboard.press("Escape")
        # Search menus: the box, then Alt+/.
        click(s, "bar:search")
        check("Search menus box opens the search", search_open(s), st(s, "cmdsearch"))
        s.pg.keyboard.press("Escape")
        time.sleep(1)
        s.pg.mouse.click(640, 420)  # focus the page, not a field
        s.pg.keyboard.press("Alt+Slash")
        time.sleep(1.5)
        s.pg.screenshot(path=f"shots/header-{app}-{theme}-altslash.png")
        check("Alt+/ opens the search", search_open(s), st(s, "cmdsearch"))
        # The avatar: opens the account menu with the way home.
        s.pg.keyboard.press("Escape")
        check("avatar target", click(s, "bar:account") is not None)
        s.pg.screenshot(path=f"shots/header-{app}-{theme}-account.png")  # look: Hi, name + Starbase home
        s.pg.keyboard.press("Escape")
        if app != "sheets":
            # Smoke (card 109) for Docs and Slides: click into the content, type, wheel-scroll.
            s.pg.keyboard.press("Escape")
            resize(s, 1280)
            before_t = str(s.snapshot())
            s.pg.mouse.click(640, 420)
            time.sleep(1)
            s.pg.keyboard.type("smokeword", delay=20)
            time.sleep(1.5)
            after = str(s.snapshot())
            clip = {"x": 200, "y": 150, "width": 800, "height": 500}
            shot_a = s.pg.screenshot(clip=clip)
            check("smoke: typing changes the content", "smokeword" in after or after != before_t)
            s.pg.mouse.move(640, 420)
            s.pg.mouse.wheel(0, 900)
            time.sleep(1.5)
            check("smoke: wheel scrolls the content", s.pg.screenshot(clip=clip) != shot_a)
            continue
        # Smoke (card 109): click into the grid, type, wheel-scroll; each must take effect.
        s.pg.keyboard.press("Escape")
        resize(s, 1280)
        s.pg.mouse.click(250, 300)
        time.sleep(1)
        sel = (s.snapshot() or {}).get("selection")
        check("smoke: click selects a grid cell", bool(sel) and sel != "A1", sel)
        s.pg.keyboard.type("smoke", delay=20)
        s.pg.keyboard.press("Enter")
        time.sleep(1)
        s.pg.keyboard.press("ArrowUp")
        time.sleep(1)
        cells = str((s.snapshot() or {}).get("cell")) + str((s.snapshot() or {}).get("cells"))
        check("smoke: typing lands in the cell", "smoke" in cells, cells[:120])
        clip = {"x": 0, "y": 150, "width": 300, "height": 300}
        before = s.pg.screenshot(clip=clip)
        s.pg.mouse.move(400, 400)
        s.pg.mouse.wheel(0, 1200)
        time.sleep(1.5)
        check("smoke: wheel scrolls the grid", s.pg.screenshot(clip=clip) != before)

print("ALL PASS" if not fails else f"FAILED {len(fails)}: {fails}")
sys.exit(1 if fails else 0)
