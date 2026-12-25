#!/usr/bin/env python3
"""Docs' and Slides' scroll bars with the pointer elsewhere: File > Print, the font list, the Format menu, side
panes and dialogs, light + dark, in a usual and a small window. Pictures to look at: bars-<what>-<theme>[-<tag>].png.
Run: card619-scroll-bars-pictures.py --testn N [--tag before] [--only print,fonts] [--browser firefox]"""
import os, sys

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

USUAL, SMALL = (1440, 900), (1200, 600)
# name, window, what opens it (hook commands)
OPENED = [
    ("print", USUAL, "file.print", {}), ("print-small", SMALL, "file.print", {}),
    ("symbols", SMALL, "insert.symbol", {}), ("emoji", SMALL, "stardocs.emoji", {}),
    ("page-setup", SMALL, "ui.dialog:pageSetup", {}), ("paragraph", SMALL, "ui.dialog:paragraph", {}),
    ("bookmark", SMALL, "ui.dialog:bookmark", {}), ("shortcuts", SMALL, "stardocs.shortcuts", {}),
    ("outline", SMALL, "view.navigationPane", {"value": True}),
]


def arg(name, default=None):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else default


def run(testn, base):
    tag, only, bad = arg("--tag"), arg("--only"), 0
    for theme in ["light", "dark"]:
        with Session(arg("--browser", "chromium"), testn=testn, base=base, outdir="shots", theme=theme) as s:
            def shot(name, size):
                s.pg.mouse.move(size[0] - 12, size[1] // 2); s.pg.wait_for_timeout(700)
                s.pg.screenshot(path=f"shots/bars-{name}-{theme}{'-' + tag if tag else ''}.png")

            s.sign_in("ada"); s.pg.set_viewport_size({"width": 1440, "height": 900}); s.open("docs")
            path = s.pg.evaluate("location.pathname + location.search")
            for i in range(30):
                s.hook("text.insert", text=f"Heading {i}"); s.hook("para.style", style="Heading 1"); s.hook("text.newParagraph")
            s.need(s.wait_for(lambda: s.snapshot("shell.saveIcon") == "saved", 60), "the document is saved")
            for name, size, cmd, kw in OPENED:
                if only and name not in only.split(","): continue
                s.pg.set_viewport_size({"width": size[0], "height": size[1]}); s.open("docs", path=path); s.pg.wait_for_timeout(800)
                try: s.hook(cmd, **kw)
                except AssertionError as e: print(f"FAIL [{theme}] {name}: {e}", flush=True); bad += 1; continue
                s.pg.wait_for_timeout(800); shot(name, size)
            for name, target in [("fonts", "toolbar:font"), ("format-menu", "menu:Format")]:
                if only and name not in only.split(","): continue
                s.pg.set_viewport_size({"width": 1200, "height": 600}); s.open("docs", path=path); s.pg.wait_for_timeout(800)
                t = s.need(s.wait_for(lambda: (s.snapshot("targets") or {}).get(target), 10), target) or s.snapshot("targets")[target]
                s.click_xy(*t, name=target); shot(name, SMALL)
            if not only or "slides" in only:
                s.pg.set_viewport_size({"width": 1200, "height": 600}); s.open("slides")
                for _ in range(12): s.hook("slide.new")
                s.pg.wait_for_timeout(1200); shot("slides", SMALL)
    print("DONE" if not bad else f"{bad} did not open", flush=True)
    return bad


if __name__ == "__main__":
    if "--remote" not in sys.argv:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-briefs/linespacing"))
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/card619bars", pyname="card619_bars.py", shots_to=out))
    n = arg("--testn")
    sys.exit(1 if run(int(n) if n else None, arg("--base")) else 0)
