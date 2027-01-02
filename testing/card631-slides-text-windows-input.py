#!/usr/bin/env python3
"""Card 631, real input: Slides' Format > Font and Format > Line and paragraph spacing, used on a centred, bold title of
44 pt. Only what the person changes may change, one Undo takes it back, Cancel changes nothing.
Judged by the slide itself, so that it also runs against a build without the repair (and fails there).
Args: --testn N [--browser chromium|firefox]. Shots: shots/c631w-*.png. Exit 1 on a FAIL."""
import argparse, os, re, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run

NEEDS = {}
LINES = "Line and paragraph spacing"
# Where things stand in the two windows, from the middle of the page (read from the pictures).
ITALIC, AT, FAMILY = (-58, -172), (91, -56), (150, -198)
OK, CANCEL = {"font": (194, 74), "line": (194, 78)}, {"font": (116, 74), "line": (116, 78)}
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        failed.append(name)


def targets(s): return s.snapshot("targets") or {}


def looks(s):
    """What the words and their paragraph have, out of the slide, and the slide to the letter."""
    dump = s.snapshot("shapeDump") or ""
    keys = ("font", "size", "bold", "italic", "align", "margin_left", "line_spacing")
    return {k: re.findall(r"\b" + k + r": ((?:Some\((?:\w+\([^()]*\)|[^()]*)\))|\w+)", dump) for k in keys}, dump


def title(s):
    s.hook("slide.new", layout="blank")
    i = s.hook("insert.textBox", rect=[40, 40, 800, 120])["id"]
    s.hook("text.edit", id=i)
    s.hook("text.insert", text="Quarterly review")
    s.hook("text.move", to="start", extend=True)
    s.hook("format.fontDialog", family="Liberation Serif", size=44, bold=True, color="#C00000")
    s.hook("format.paragraphDialog", align="center", indentLeft=36, lineSpacing=1)
    time.sleep(1)


def pick(s, row):
    s.click_text("menu:Format")
    s.wait_for(lambda: f"item:{row}" in targets(s), 6)
    s.click_xy(*targets(s)[f"item:{row}"][:2], settle=1.2)


def window(s, name, at):
    """`at`: where things stand in the window, from its middle (the middle of the page)."""
    w = s.pg.viewport_size
    s.click_xy(w["width"] / 2 + at[0], w["height"] / 2 + at[1], settle=0.8)


def run(s, b):
    s.pg.set_viewport_size({"width": 1440, "height": 800})
    s.open("slides")
    time.sleep(3)
    for short, row, key, change in (("font", "Font…", "italic", ITALIC), ("line", LINES, "line_spacing", AT)):
        title(s)
        was = looks(s)
        check(f"{b} {short}: control: the title is 44 pt, bold, centred", all(w in was[0][k] for k, w in (("size", "Some(44.0)"), ("bold", "Some(true)"), ("align", "Some(Center)"))), was[0])
        s.shot(f"c631w-{b}-{short}-1-title")
        pick(s, row)
        s.shot(f"c631w-{b}-{short}-2-window")
        window(s, "Cancel", CANCEL[short])
        check(f"{b} {short}: Cancel changes nothing", looks(s) == was, looks(s)[0])
        pick(s, row)
        window(s, "the change", change)
        if row == LINES:
            s.key("ctrl+a")
            s.pg.keyboard.type("1.5")
            time.sleep(0.5)
        s.shot(f"c631w-{b}-{short}-3-changed")
        window(s, "OK", OK[short])
        if s.snapshot("status") == "Choose a font":  # an empty window makes the person choose one: as they would, and OK again
            window(s, "the list of fonts", FAMILY)
            s.shot(f"c631w-{b}-{short}-3-fonts")
            window(s, "a font", (FAMILY[0] - 150, FAMILY[1] + 40))
            s.shot(f"c631w-{b}-{short}-3-font-chosen")
            window(s, "OK", OK[short])
        s.shot(f"c631w-{b}-{short}-4-after")
        now = looks(s)
        check(f"{b} {short}: OK changed what was changed", now[0] != was[0] and now[0][key] != was[0][key], now[0])
        other = [k for k in was[0] if k != key and was[0][k] != now[0][k]]
        check(f"{b} {short}: and nothing else", not other, {k: (was[0][k], now[0][k]) for k in other})
        s.key("Escape")
        s.key("Escape")
        s.key("ctrl+z")
        check(f"{b} {short}: one Undo takes it back", s.snapshot("shapeDump") == was[1], looks(s)[0])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--remote", action="store_true")
    ap.add_argument("--shots", default=os.path.expanduser("~/.cache/starbase-shots/c631w"))
    o = ap.parse_args()
    if not o.remote:
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c631w", shots_to=o.shots))
    for b in [o.browser] if o.browser else ["chromium", "firefox"]:
        with Session(b, testn=o.testn, outdir="shots", theme="light") as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            run(s, b)
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
