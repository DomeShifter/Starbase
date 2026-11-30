"""Card 52 design A5: the two-line editor header (Sheets), with real input, via starbase_ui (on the build box).
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Runs light, then dark.
Checks: a 150-character file name keeps the menus under the name and Share, account, save chip and
"Search menus" on screen at 1280, 960 and 640 px (the gap between the blocks is kept; menus that do
not fit are in "More"); the save chip opens version history; Ctrl+Shift+F and the labelled
"Show menus" control hide/show the menus; F10 puts the keyboard on the menu row; Alt+/ and the
Search menus box open the command search. Shots: header-<theme>-<width>.png (look at them against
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
KEY = "starbase.compact.sheets"
LONG = ("Allotment association budget for the spring and summer season with every plot, shed, "
        "water butt and compost bay listed v3 final draft")[:150].ljust(150, "x")


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {tag}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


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
    s.pg.reload(wait_until="commit")
    s.pg.wait_for_function("window.starsheets", timeout=180000)
    time.sleep(3)
    set_theme(s)


def set_theme(s):
    """Sheets keeps its own theme (the browser colour preference alone left the dark shots light): ask for it."""
    try:
        s.hook("view.theme", mode=tag)
    except Exception as e:
        print("theme switch failed:", e, flush=True)
    time.sleep(1)


for theme in ("light", "dark"):
    tag = theme
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        s.open("sheets", path="/?new=1&test")
        time.sleep(2)
        s.pg.evaluate(f"localStorage.removeItem('{KEY}')")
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
            hdr = snap.get("header") or {}
            name, file_ = t.get("header:name"), t.get("menu:File")
            check(f"{w}: menus under the name", bool(name and file_) and file_[1] > name[1] + 15, (name, file_))
            for k in ("bar:save", "bar:search", "bar:share", "bar:account"):
                p = t.get(k)
                check(f"{w}: {k} on screen", bool(p) and 0 < p[0] < w and 0 < p[1] < 80, p)
            check(f"{w}: gap kept", hdr.get("gap") == (32 if w >= 960 else 24), hdr)
            shown, total = hdr.get("menus_shown"), hdr.get("menus")
            check(f"{w}: menus shown or in More", bool(shown) and (shown == total or t.get("menu:More") is not None), hdr)
            check(f"{w}: no 'Menu' fold", t.get("menu:Menu") is None)
            s.pg.screenshot(path=f"shots/header-{theme}-{w}.png")
        resize(s, 1280)
        # The chip = version history.
        click(s, "bar:save")
        time.sleep(2)
        s.pg.screenshot(path=f"shots/header-{theme}-history.png")
        s.pg.keyboard.press("Escape")
        reload(s)
        # Compact: shortcut, then the labelled control.
        s.pg.keyboard.press("Control+Shift+F")
        time.sleep(1)
        check("compact by shortcut", s.snapshot("compact") is True and tgt(s, "menu:View") is None)
        s.pg.screenshot(path=f"shots/header-{theme}-compact.png")
        click(s, "toolbar:compact")
        check("'Show menus' brings them back", s.snapshot("compact") is False and tgt(s, "menu:View") is not None)
        # F10 + arrows + Enter opens a menu (look at the shot: Edit open).
        s.pg.keyboard.press("F10")
        s.pg.keyboard.press("ArrowRight")
        s.pg.keyboard.press("Enter")
        time.sleep(1)
        s.pg.screenshot(path=f"shots/header-{theme}-f10.png")
        s.pg.keyboard.press("Escape")
        s.pg.keyboard.press("Escape")
        # Search menus: the box, then Alt+/.
        click(s, "bar:search")
        check("Search menus box opens the search", bool((s.snapshot() or {}).get("cmdsearch")), s.snapshot("cmdsearch"))
        s.pg.keyboard.press("Escape")
        s.pg.keyboard.press("Alt+Slash")
        time.sleep(1)
        check("Alt+/ opens the search", bool((s.snapshot() or {}).get("cmdsearch")), s.snapshot("cmdsearch"))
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
