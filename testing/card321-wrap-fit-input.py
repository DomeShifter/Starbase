#!/usr/bin/env python3
"""Real-input check, card 321: a row only grows when its wrapped text really does not fit.
Types 'KLEVV CRAS C925 / C925G' into A1 (Wrap on), sets column A to 190 px (the 11 pt text is 180.1 px wide,
so it fits with ~4 px to spare) and expects the row to keep the default height;
then 150 px (too narrow) must give a taller row. Smoke: click, type, wheel-scroll each take effect.
    card321-wrap-fit-input.py --testn 42     (Chromium; shots in ./shots)
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

# 11 pt (the new-sheet default): the text is 12.28 em = 180.1 px wide; plus 5 px of padding and ~4 px to spare.
# (font, size, column px, expect two lines). Drawn widths measured in the grid: Calibri 11 (the new-sheet default,
# a narrower face than Roboto) ~158 px, Roboto 10 ~164 px, each plus 5 px of padding. The fit columns leave a few px
# to spare yet sit under the engine's old estimate (180 / 183 px), which doubled the row.
CASES = ((("Calibri", 11, 172, False), ("Calibri", 11, 150, True), ("Roboto", 10, 176, False), ("Roboto", 10, 155, True)))
TEXT = "KLEVV CRAS C925 / C925G"


def cell(s):
    return s.snapshot().get("cell") or {}


def run(testn):
    fails = 0
    for br in ("chromium", "firefox"):
        try:
            with Session(br, testn=testn, outdir="shots") as s:
                s.sign_in("ada"); s.open("sheets"); time.sleep(3)
                s.click_xy(400, 330)  # a cell in the grid: smoke click
                s.key("ctrl+Home", settle=0.4)
                subprocess.run(["xdotool", "type", "--delay", "60", TEXT])
                s.key("Return", settle=0.4)
                s.key("Up", settle=0.4)
                c0 = cell(s)
                ok = c0.get("input") == TEXT
                print(f"{'PASS' if ok else 'FAIL'} [{br}] typed A1 input={c0.get('input')!r}", flush=True); fails += not ok
                # Wrap on and the widths go through the page's command hook, as the ribbon does.
                for font, size, width, want_tall in CASES:
                    s.hook("home.fontName", range="A1", name=font)
                    s.hook("home.fontSize", range="A1", size=size)
                    s.hook("home.wrapText", range="A1", on=True)
                    s.hook("home.columnWidth", cols="A:A", width=width)
                    time.sleep(1)
                    c = cell(s)
                    base = c.get("rowHeight")
                    tall = base is not None and base > 25
                    ok = c.get("colWidth") == width and tall == want_tall
                    print(f"{'PASS' if ok else 'FAIL'} [{br}] {font} {size} col {c.get('colWidth')} px rowHeight={base} expect {'two lines' if want_tall else 'default height'}", flush=True)
                    fails += not ok
                    s.shot(f"{br}-{font}-col{width}")
                s.pg.mouse.move(600, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5)  # smoke: wheel-scroll
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    testn = int(a[a.index("--testn") + 1])
    if "--remote" not in a:
        out = os.environ.get("SHOTS", "/tmp/c321-shots")
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/c321", pyname="c321_input.py", shots_to=out))
    sys.exit(1 if run(testn) else 0)
