#!/usr/bin/env python3
"""Card 52 step 4: Sheets working space, with real input, via starbase_ui (on the build box).
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Runs light, then dark.
Checks: two rows at 1280 px (name+menus, then the toolbar; the formula bar is the content strip below);
at 700 px the extra tools are in the "..." button and one works from there, and the menus that do not fit overflow into
"More" (menus never fold into one "Menu"); Ctrl+Shift+F and View > Show the menus hide the menus and that survives a reload; View > Full
screen and F11 enter full screen, Esc leaves. Smoke: click a cell, type, wheel-scroll the grid.
Targets are centre points [x, y] from the test hook (house::targets)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/sheets-ws-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
tag = ""
KEY = "starbase.compact.sheets"


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {tag}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(f"{tag}: {name}")


def fs(s):
    return bool(s.pg.evaluate("!!document.fullscreenElement"))


def tgt(s, name):
    t = (s.snapshot() or {}).get("targets") or {}
    return t.get(name)


def resize(s, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    time.sleep(2)


def reload(s):
    s.pg.reload(wait_until="commit")
    s.pg.wait_for_function("window.starsheets", timeout=180000)
    time.sleep(3)


for theme in ("light", "dark"):
    tag = theme
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        s.open("sheets", path="/?new=1&test")
        time.sleep(2)
        s.pg.evaluate(f"localStorage.removeItem('{KEY}')")
        reload(s)
        resize(s, 1280)
        # Two rows at 1280 px: the menus sit in the name row, the toolbar is below it.
        row, bar, view = tgt(s, "chrome:title-menus"), tgt(s, "chrome:toolbar"), tgt(s, "menu:View")
        check("1280: row targets exist", bool(row and bar and view), (row, bar, view))
        if row and bar and view:
            check("1280: menus are in the name row", abs(view[1] - row[1]) < 20, (view, row))
            check("1280: toolbar is a second row below", bar[1] > row[1] + 20, (bar, row))
        check("1280: no 'Menu' fold", tgt(s, "menu:Menu") is None and s.snapshot("menus_folded") is False)
        s.shot(f"sheets-1280-{theme}")
        # 700 px: extra tools move into "...", and one works from there (Functions menu or a button).
        resize(s, 700)
        check("700: no 'Menu' fold, menus overflow into More", tgt(s, "menu:Menu") is None and tgt(s, "menu:File") is not None and tgt(s, "menu:More") is not None)
        right = [tgt(s, n) for n in ("bar:save", "bar:share")]
        mn = tgt(s, "menu:More")
        if mn and all(right):
            check("700: More ends left of the right-hand buttons", mn[0] + 30 < min(r[0] for r in right), (mn, right))
        hidden = s.snapshot("toolbar_hidden")
        more = tgt(s, "toolbar:more")
        check("700: some tools are in '...'", bool(hidden) and hidden > 0 and more is not None, (hidden, more))
        if more:
            s.click_xy(more[0], more[1])
            time.sleep(1)
            s.shot(f"sheets-700-more-{theme}")
            link = tgt(s, "more:link")  # "Insert link" is near the end: hidden at 700 px
            check("700: '...' menu lists 'Insert link'", link is not None)
            if link:
                s.click_xy(link[0], link[1])
                time.sleep(1)
                s.shot(f"sheets-700-link-{theme}")  # expect the insert-link dialog
            s.key("Escape")
        resize(s, 1280)
        # Ctrl+Shift+F hides the menus, survives a reload, and brings them back.
        s.key("ctrl+shift+f")
        check("compact: menus hidden", s.snapshot("compact") is True and tgt(s, "menu:View") is None, s.snapshot("compact"))
        # Card 142 slice 5b: kept on the account once the settings are read, else in this browser.
        on_account = ((s.snapshot("settings") or {}).get("values") or {}).get("compact") is True
        check("compact: stored", on_account or s.pg.evaluate(f"localStorage.getItem('{KEY}')") is not None)
        reload(s)
        check("compact survives a reload", s.snapshot("compact") is True and tgt(s, "menu:View") is None, s.snapshot("compact"))
        check("compact: formula bar and toolbar stay", tgt(s, "chrome:toolbar") is not None)
        s.shot(f"sheets-compact-{theme}")
        arrow = tgt(s, "toolbar:compact")
        if arrow:
            s.click_xy(arrow[0], arrow[1])
        check("arrow: menus back", s.snapshot("compact") is False and tgt(s, "menu:View") is not None)
        # View > Show the menus (ticked) hides them too.
        s.click_text("menu:View")
        s.click_text("Show the menus")
        check("View > Show the menus hides them", s.snapshot("compact") is True)
        s.key("ctrl+shift+f")
        check("compact off again", s.snapshot("compact") is False)
        # Full screen: View > Full screen, then F11, each left with Esc.
        s.click_text("menu:View")
        s.click_text("Full screen")
        check("View > Full screen enters", bool(s.wait_for(lambda: fs(s), secs=8)))
        check("snapshot says fullscreen", s.snapshot("fullscreen") is True)
        s.key("Escape")
        check("Esc leaves (menu entry)", bool(s.wait_for(lambda: not fs(s), secs=8)))
        s.key("F11")
        check("F11 enters", bool(s.wait_for(lambda: fs(s), secs=8)))
        s.shot(f"sheets-f11-{theme}")
        s.key("Escape")
        check("Esc leaves (F11)", bool(s.wait_for(lambda: not fs(s), secs=8)))
        n0 = len(s.snapshot("sheets") or [])
        s.key("shift+F11")
        time.sleep(1)
        check("Shift+F11 adds a sheet", len(s.snapshot("sheets") or []) == n0 + 1 and not fs(s), (n0, s.snapshot("sheets")))
        # Smoke: click a cell, type, wheel-scroll the grid.
        a0 = s.snapshot("active")
        s.click_xy(400, 400)
        a1 = s.snapshot("active")
        check("smoke: a click moves the active cell", a1 and a1 != a0, (a0, a1))
        s.pg.keyboard.type("hello52", delay=80)
        s.shot(f"sheets-typing-{theme}")
        s.pg.keyboard.press("Enter")
        time.sleep(1)
        s.pg.keyboard.press("ArrowUp")  # Enter moved the selection down; step back onto the typed cell
        s.shot(f"sheets-committed-{theme}")
        ok = s.wait_for(lambda: "hello52" in str(s.snapshot("cell")) or "hello52" in str(s.snapshot("cells")), secs=8)
        check("smoke: typed text lands in the cell", ok, (s.snapshot("cell"), s.snapshot("active")))
        before = s.pg.screenshot()
        s.pg.mouse.move(600, 500)
        s.pg.mouse.wheel(0, 800)
        time.sleep(1)
        check("smoke: wheel scrolls the grid", s.pg.screenshot() != before)

print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
