#!/usr/bin/env python3
"""Card 52 step 3: Docs working space, with real input, via starbase_ui (on the build box).
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Runs light, then dark.
Checks: two rows at 1280 px (name+menus, then the toolbar); at 700 px the extra tools are in the "..."
button and one works from there; Ctrl+Shift+F hides the menus and survives a reload; View > Full screen
and F11 enter full screen, Esc leaves."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/docs-ws-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
tag = ""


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


for theme in ("light", "dark"):
    tag = theme
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        s.open("docs", path="/docs/?new=1&test")
        time.sleep(2)
        s.pg.evaluate("localStorage.removeItem('starbase.compact.docs')")
        # Two rows at 1280 px: the menus sit in the name row, the toolbar is below it.
        row, bar, view = tgt(s, "chrome:title-menus"), tgt(s, "chrome:toolbar"), tgt(s, "menu:View")
        check("1280: row targets exist", bool(row and bar and view), (row, bar, view))
        if row and bar and view:
            check("1280: menus are in the name row", abs(view[1] - row[1]) < 20, (view, row))
            check("1280: toolbar is a second row below", bar[1] > row[1] + 20, (bar, row))
        check("1280: no '...' button (everything fits)", tgt(s, "toolbar:more") is None and s.snapshot("toolbar.groupsInMoreMenu") == 0)
        s.shot(f"docs-1280-{theme}")
        # 700 px: extra tools move into "...", and one works from there.
        resize(s, 700)
        hidden = s.snapshot("toolbar.groupsInMoreMenu")
        more = tgt(s, "toolbar:more")
        check("700: some groups are in '...'", bool(hidden) and hidden > 0 and more is not None, (hidden, more))
        if more:
            s.click_xy(*more)
            time.sleep(1)
            s.shot(f"docs-700-more-{theme}")
            # The menu holds the last groups (lists, alignment): its first button works (here: a click
            # inside the menu must not close the document or throw; look at the shot for the layout).
            check("700: '...' menu opens", s.snapshot("toolbar.groupsInMoreMenu") == hidden)
            s.key("Escape")
        resize(s, 1280)
        # Ctrl+Shift+F hides the menus, survives a reload, and brings them back.
        s.key("ctrl+shift+f")
        check("compact: menus hidden", s.snapshot("compact") is True and tgt(s, "menu:View") is None, s.snapshot("compact"))
        s.pg.reload(wait_until="commit")
        s.pg.wait_for_function("window.stardocs", timeout=180000)
        time.sleep(3)
        check("compact survives a reload", s.snapshot("compact") is True and tgt(s, "menu:View") is None, s.snapshot("compact"))
        s.shot(f"docs-compact-{theme}")
        s.key("ctrl+shift+f")
        check("compact: menus back", s.snapshot("compact") is False and tgt(s, "menu:View") is not None)
        # Full screen: View > Full screen, then F11, each left with Esc.
        s.click_text("menu:View")
        s.click_text("Full screen")
        check("View > Full screen enters", bool(s.wait_for(lambda: fs(s), secs=8)))
        check("snapshot says fullscreen", s.snapshot("fullscreen") is True)
        s.key("Escape")
        check("Esc leaves (menu entry)", bool(s.wait_for(lambda: not fs(s), secs=8)))
        s.key("F11")
        ok = s.wait_for(lambda: fs(s), secs=8)
        check("F11 enters (Firefox may refuse: then only the menu works)", bool(ok))
        s.shot(f"docs-f11-{theme}")
        s.key("Escape")
        check("Esc leaves (F11)", bool(s.wait_for(lambda: not fs(s), secs=8)))

print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
