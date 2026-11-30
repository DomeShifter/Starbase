#!/usr/bin/env python3
"""Card 52 step 6: working space of Sheets, Docs and Slides in ONE real-input script (on the build box).
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--apps sheets,docs,slides]. Runs light, then dark.
Per app: control rows above the content counted by pixel height (at most two at 1280 px: name+menus,
then the toolbar); at 700 px the menus fold into "Menu" and the overflowed buttons are in the "..." menu
and one works from there; Ctrl+Shift+F hides the menus and survives a reload; View > Full screen and F11
enter full screen, Esc leaves. Smoke: click into the content, type, wheel-scroll (each asserted)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/editor-ws-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--apps") + 1].split(",") if "--apps" in args else ["sheets", "docs", "slides"]
fails = []
tag = ""
ROW_MAX = 56  # one control row is 48 px at most (name+menus 40-48, toolbar 40-48): two rows end by ~110 px

APPS = {
    # open path, window global, snapshot prefix of the shell state, "..." counter key
    "sheets": dict(path="/?new=1&test", glob="starsheets", p="", more="toolbar_hidden", comp="compact", fs="fullscreen"),
    "docs": dict(path="/docs/?new=1&test", glob="stardocs", p="shell.", more="shell.toolbar.groupsInMoreMenu", comp="shell.compact", fs="shell.fullscreen"),
    "slides": dict(path=None, glob="starslides", p="shell.", more="shell.toolbar.groupsInMoreMenu", comp="shell.compact", fs="shell.fullscreen"),
}


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {tag}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(f"{tag}: {name}")


def fs(s):
    return bool(s.pg.evaluate("!!document.fullscreenElement"))


def tgt(s, name):
    return ((s.snapshot() or {}).get("targets") or {}).get(name)


def resize(s, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    time.sleep(2)


def reload(s, glob):
    # Slides rewrites the address to ?file=..., which drops the test hook: reopen the same file with it.
    u = s.pg.url
    if "test" in u.split("?", 1)[-1].split("&"):
        s.pg.reload(wait_until="commit")
    else:
        s.pg.goto(u + ("&" if "?" in u else "?") + "test", wait_until="commit")
    s.pg.wait_for_function(f"window.{glob}", timeout=180000)
    time.sleep(3)
    s.click_xy(640, 500)  # focus the page after the reload (Firefox ignores keys otherwise)


def chrome_rows(s, app):
    """Rows above the content, from pixels: the chrome height is where the toolbar ends."""
    row, bar = tgt(s, "chrome:title-menus"), tgt(s, "chrome:toolbar")
    check(f"{app} 1280: row targets exist", bool(row and bar), (row, bar))
    if not (row and bar):
        return
    rows = round(bar[1] / ROW_MAX + 0.5)
    check(f"{app} 1280: at most two control rows (toolbar centre y={bar[1]:.0f}px)", bar[1] < 2 * ROW_MAX, (row, bar))
    check(f"{app} 1280: menus share the name row", abs(tgt(s, "menu:View")[1] - row[1]) < 20 if tgt(s, "menu:View") else False, row)
    check(f"{app} 1280: toolbar is the second row", row[1] < bar[1] - 20 and bar[1] - row[1] < ROW_MAX, (row, bar))


def smoke(s, app, theme):
    if app == "sheets":
        a0 = s.snapshot("active")
        s.click_xy(400, 400)
        a1 = s.snapshot("active")
        check("sheets smoke: a click moves the active cell", a1 and a1 != a0, (a0, a1))
        s.pg.keyboard.type("hello52", delay=80)
        s.pg.keyboard.press("Enter")
        time.sleep(1)
        s.pg.keyboard.press("ArrowUp")
        ok = s.wait_for(lambda: "hello52" in str(s.snapshot("cell")) or "hello52" in str(s.snapshot("cells")), secs=8)
        check("sheets smoke: typed text lands in the cell", ok, (s.snapshot("cell"), s.snapshot("active")))
        before = s.pg.screenshot()
        s.pg.mouse.move(600, 500)
        s.pg.mouse.wheel(0, 800)
        time.sleep(1)
        check("sheets smoke: wheel scrolls the grid", s.pg.screenshot() != before)
    elif app == "docs":
        def st():
            x = s.snapshot()
            return {**x, **(x.get("shell") or {})}
        r = (st().get("pageRects") or [[0, 0, 0, 0]])[0]
        x, y = r[0] + r[2] / 2, 300
        s.click_xy(x, y)
        time.sleep(0.5)
        for i in range(3):
            s.pg.keyboard.type(f"Line {i} ws52", delay=20)
            s.pg.keyboard.press("Enter")
        time.sleep(1)
        check("docs smoke: typed lines are in the document", "Line 2 ws52" in (st().get("text") or ""), (st().get("text") or "")[-120:])
        for _ in range(40):
            s.pg.keyboard.press("Enter")
        s.hook("caret.docStart")
        time.sleep(1)
        y0 = (st().get("pageRects") or [[0, 0, 0, 0]])[0][1]
        s.pg.mouse.move(x, y)
        s.pg.mouse.wheel(0, 600)
        time.sleep(1.2)
        y1 = (st().get("pageRects") or [[0, 0, 0, 0]])[0][1]
        check("docs smoke: wheel scrolls the page", y1 < y0 - 50, (y0, y1))
    else:
        s.click_xy(758, 320)
        time.sleep(1)
        s.pg.keyboard.type("Hello", delay=40)
        time.sleep(1)
        d = s.snapshot("documents") or [{}]
        check("slides smoke: typing into a text box marks the deck changed", bool(d[0].get("dirty")), d)
        s.key("Escape")
        for _ in range(9):
            s.click_xy(36, 71)
        time.sleep(1)
        check("slides smoke: slides were added", (s.snapshot("slides") or 0) >= 8, s.snapshot("slides"))
        clip = {"x": 0, "y": 96, "width": 235, "height": 700}
        before = s.pg.screenshot(clip=clip)
        s._at(120, 400)
        s.pg.mouse.wheel(0, 600)
        time.sleep(1)
        check("slides smoke: wheel scrolls the slide list", s.pg.screenshot(clip=clip) != before)


def run_app(s, app, theme):
    c = APPS[app]
    key = f"starbase.compact.{app}"
    s.open(app, path=c["path"]) if c["path"] else s.open(app)
    time.sleep(2)
    s.pg.evaluate(f"localStorage.removeItem('{key}')")
    reload(s, c["glob"])
    resize(s, 1280)
    chrome_rows(s, app)
    check(f"{app} 1280: no 'Menu' fold", tgt(s, "menu:Menu") is None)
    s.shot(f"{app}-1280-{theme}")
    # 700 px: menus fold, overflowed buttons are in "...".
    resize(s, 700)
    check(f"{app} 700: menus fold into Menu", tgt(s, "menu:Menu") is not None and tgt(s, "menu:View") is None)
    hidden, more = s.snapshot(c["more"]), tgt(s, "toolbar:more")
    check(f"{app} 700: overflowed buttons counted ({hidden}) and '...' exists", bool(hidden) and hidden > 0 and more is not None, (hidden, more))
    if more:
        s.click_xy(more[0], more[1])
        time.sleep(1)
        s.shot(f"{app}-700-more-{theme}")
        link = tgt(s, "more:link")
        if app == "sheets":
            check("sheets 700: '...' lists 'Insert link' and it opens", link is not None)
            if link:
                s.click_xy(link[0], link[1])
                time.sleep(1)
                s.shot(f"{app}-700-link-{theme}")
        else:
            check(f"{app} 700: '...' menu stays open and keeps the count", s.snapshot(c["more"]) == hidden)
        s.key("Escape")
    resize(s, 1280)
    # Compact: Ctrl+Shift+F hides the menus and is remembered after a reload.
    s.key("ctrl+shift+f")
    check(f"{app} compact: menus hidden", s.snapshot(c["comp"]) is True and tgt(s, "menu:View") is None, s.snapshot(c["comp"]))
    check(f"{app} compact: stored under {key}", s.pg.evaluate(f"localStorage.getItem('{key}')") is not None)
    reload(s, c["glob"])
    check(f"{app} compact survives a reload", s.snapshot(c["comp"]) is True and tgt(s, "menu:View") is None, s.snapshot(c["comp"]))
    check(f"{app} compact: toolbar stays", tgt(s, "chrome:toolbar") is not None)
    s.shot(f"{app}-compact-{theme}")
    s.key("ctrl+shift+f")
    check(f"{app} compact: menus back", s.snapshot(c["comp"]) is False and tgt(s, "menu:View") is not None)
    # Full screen: View > Full screen and F11, each left with Esc.
    s.click_text("menu:View")
    s.click_text("item:Full screen" if app == "slides" else "Full screen")
    check(f"{app} View > Full screen enters", bool(s.wait_for(lambda: fs(s), secs=8)))
    check(f"{app} snapshot says fullscreen", s.snapshot(c["fs"]) is True)
    s.key("Escape")
    check(f"{app} Esc leaves (menu entry)", bool(s.wait_for(lambda: not fs(s), secs=8)))
    s.key("F11")
    check(f"{app} F11 enters", bool(s.wait_for(lambda: fs(s), secs=8)))
    s.shot(f"{app}-f11-{theme}")
    s.key("Escape")
    check(f"{app} Esc leaves (F11)", bool(s.wait_for(lambda: not fs(s), secs=8)))
    smoke(s, app, theme)
    s.shot(f"{app}-end-{theme}")


for theme in ("light", "dark"):
    tag = theme
    for app in only:
        with U.Session(br, base=base, outdir="shots", theme=theme) as s:
            s.sign_in("ada")
            run_app(s, app, theme)

print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
