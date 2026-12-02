#!/usr/bin/env python3
# Last updated: 2026-12-02T00:00:45Z
"""Live screenshots of Drive and Photos in the states of the card 170 full mockup set
(~/.cache/mockups/card170-sidemenu/full), for side-by-side comparison. Seed first: card170_seed.py.
Local: card170_shots.py URL OUTDIR  (ships itself to CT105 and pulls the shots into OUTDIR).
Shots are named live-<frame>.png after the mockup frame numbers (mock-NN.png)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui
from starbase_ui import Session

# (frame, app, theme, width, height, what to open)
FRAMES = [
    ("00", "photos", "dark", 1280, 800, "lake"), ("01", "photos", "dark", 960, 720, "lake"),
    ("02", "drive", "light", 1280, 800, "lake"), ("03", "drive", "light", 960, 720, "lake"),
    ("04", "drive", "dark", 1280, 800, "lake"), ("05", "drive", "dark", 960, 720, "lake"),
    ("06", "photos", "dark", 640, 480, "drawer"), ("08", "drive", "light", 640, 480, "drawer"),
    ("11", "drive", "light", 1280, 800, "viewer"), ("15", "photos", "dark", 1280, 800, "all"),
    ("16", "drive", "light", 1280, 800, "bin"),
]


def shoot(base, theme, frames):
    with Session("chromium", base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        s.sign_in("ada")
        for f, app, _, w, h, what in frames:
            s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": h})
            s.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{1 if theme == 'dark' else 0}')"); time.sleep(2)
            p = "photos" if app == "photos" else "drive"
            if app == "photos":
                s.hook("home:photos", on=True); time.sleep(3)
            if w < 760:
                s.click_text(f"{p}:menu"); time.sleep(2)
            elif what in ("lake", "viewer"):
                want = "Lake" if what == "lake" else "Bob trip"
                row = None
                for part in ("ada", "ada/Holidays", "bob", "bob/Bob trip"):
                    row = next((k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith(want)), None)
                    if row:
                        break
                    tog = next((k for k in tg() if k.startswith(f"{p}:tree:toggle:") and k.endswith(":" + part)), None)
                    if tog:
                        s.click_text(tog); time.sleep(1.5)
                if row:
                    s.click_text(row); time.sleep(4)
            elif what == "all":
                s.click_text("photos:menu:view:all"); time.sleep(4)
            elif what == "bin":
                s.click_text("drive:menu:view:bin"); time.sleep(3)
            s.pg.mouse.move(w - 5, h - 5); time.sleep(1)
            s.shot(f"live-{f}-{theme}")
            print("shot", f, app, theme, w, what, flush=True)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    if "--remote" not in sys.argv:
        sys.exit(starbase_ui.ship_and_run(os.path.abspath(__file__), a[:1], "/tmp/c170u-shots", shots_to=a[1]))
    base = a[0]
    for theme in ("light", "dark"):
        shoot(base, theme, [x for x in FRAMES if x[2] == theme])


if __name__ == "__main__":
    main()
