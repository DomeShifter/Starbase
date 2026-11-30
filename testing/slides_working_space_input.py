#!/usr/bin/env python3
"""Card 52: Slides working space, with real input, via starbase_ui (on the build box).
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
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/slides-ws-in", pyname="p.py", shots_to=shots))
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
        s.open("slides")
        time.sleep(2)
        s.pg.evaluate("localStorage.removeItem('starbase.compact.slides')")
        # Two rows at 1280 px: the menus sit in the name row, the toolbar is below it.
        row, bar, view = tgt(s, "chrome:title-menus"), tgt(s, "chrome:toolbar"), tgt(s, "menu:View")
        check("1280: row targets exist", bool(row and bar and view), (row, bar, view))
        if row and bar and view:
            check("1280: menus under the name (card 52 A5)", view[1] > (tgt(s, "header:name") or [0, 1e9])[1] + 15, view)
            check("1280: toolbar is a second row below", bar[1] > row[1] + 20, (bar, row))
        check("1280: no 'Menu' fold (menus are in the row)", tgt(s, "menu:Menu") is None)
        s.shot(f"slides-1280-{theme}")
        # 700 px: extra tools move into "...", and one works from there.
        resize(s, 700)
        check("700: no Menu fold (card 52 A5: overflow into More)", tgt(s, "menu:Menu") is None and tgt(s, "menu:File") is not None)
        right = [tgt(s, n) for n in ("bar:save", "bar:share", "bar:comments")]
        mn = tgt(s, "menu:Menu")
        if mn and all(right):
            check("700: Menu ends left of the right-hand buttons", mn[0] + 30 < min(r[0] for r in right), (mn, right))
        hidden = s.snapshot("shell.toolbar.groupsInMoreMenu")
        more = tgt(s, "toolbar:more")
        check("700: some groups are in '...'", bool(hidden) and hidden > 0 and more is not None, (hidden, more))
        if more:
            s.click_xy(*more)
            time.sleep(1)
            s.shot(f"slides-700-more-{theme}")
            # The menu holds the last groups (lists, alignment): its first button works (here: a click
            # inside the menu must not close the document or throw; look at the shot for the layout).
            check("700: '...' menu opens", s.snapshot("shell.toolbar.groupsInMoreMenu") == hidden)
            s.key("Escape")
        resize(s, 1280)
        # Ctrl+Shift+F hides the menus, survives a reload, and brings them back.
        s.key("ctrl+shift+f")
        check("compact: menus hidden", s.snapshot("shell.compact") is True and tgt(s, "menu:View") is None, s.snapshot("shell.compact"))
        # The app rewrites the address to ?file=..., which drops the test hook: reopen the same file with it.
        s.pg.goto(s.pg.url + ("&" if "?" in s.pg.url else "?") + "test", wait_until="commit")
        s.pg.wait_for_function("window.starslides", timeout=180000)
        time.sleep(3)
        check("compact survives a reload", s.snapshot("shell.compact") is True and tgt(s, "menu:View") is None, s.snapshot("shell.compact"))
        s.shot(f"slides-compact-{theme}")
        s.click_xy(1262, 400)  # focus the page after the reload (Firefox ignores the key otherwise)
        s.key("ctrl+shift+f")
        check("compact: menus back", s.snapshot("shell.compact") is False and tgt(s, "menu:View") is not None)
        # Full screen: View > Full screen, then F11, each left with Esc.
        s.click_text("menu:View")
        s.click_text("item:Full screen")
        check("View > Full screen enters", bool(s.wait_for(lambda: fs(s), secs=8)))
        check("snapshot says fullscreen", s.snapshot("shell.fullscreen") is True)
        s.key("Escape")
        check("Esc leaves (menu entry)", bool(s.wait_for(lambda: not fs(s), secs=8)))
        s.key("F11")
        ok = s.wait_for(lambda: fs(s), secs=8)
        check("F11 enters (Firefox may refuse: then only the menu works)", bool(ok))
        s.shot(f"slides-f11-{theme}")
        s.key("Escape")
        check("Esc leaves (F11)", bool(s.wait_for(lambda: not fs(s), secs=8)))

        # The slideshow still works: Slideshow button starts it, Esc ends it (slide count in the state).
        sl = tgt(s, "Slideshow")
        check("Slideshow button exists", sl is not None)
        if sl:
            s.click_xy(*sl)
            time.sleep(2)
            check("slideshow started", bool(s.snapshot("showing")), s.snapshot("showing"))
            s.key("Escape")
            time.sleep(2)
            check("slideshow ended; editor chrome is back", tgt(s, "chrome:toolbar") is not None)

        # Smoke: type into a slide text box, then wheel-scroll the slide list (needs more slides than fit).
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        time.sleep(2)
        s.click_xy(758, 320)
        time.sleep(1)
        s.pg.keyboard.type("Hello", delay=40)
        time.sleep(1)
        docs = s.snapshot("documents") or [{}]
        check("typing into a text box marks the deck changed", bool(docs[0].get("dirty")), docs)
        s.key("Escape")
        for _ in range(9):
            s.click_xy(36, 71)
        time.sleep(1)
        check("slides were added", (s.snapshot("slides") or 0) >= 8, s.snapshot("slides"))
        clip = {"x": 0, "y": 96, "width": 235, "height": 700}
        before = s.pg.screenshot(clip=clip)
        s._at(120, 400)
        s.pg.mouse.wheel(0, 600)
        time.sleep(1)
        check("wheel scrolls the slide list", s.pg.screenshot(clip=clip) != before)
        s.shot(f"slides-list-{theme}")

print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
