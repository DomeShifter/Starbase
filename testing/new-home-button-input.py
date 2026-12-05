#!/usr/bin/env python3
"""Real-input check of the shared 'New ...' button (card 248). KEEP: extend with new app homes.
Run:  new-home-button-input.py --testn N [--browser chromium|firefox] [--theme light|dark] [--width 1280]
For each app home (Sheets, Docs, Slides, Kanban): open it through the app switcher, check the button target exists,
zoom-screenshot it (outdir shots/), click it once (a new file/board is made; the screen must change)."""
import argparse, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

HOMES = [("sheets", "sheet", "New spreadsheet"), ("docs", "doc", "New document"), ("slides", "slides", "New presentation"), ("kanban", "board", "New board")]


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/nhb", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = argparse.ArgumentParser(); a.add_argument("--testn", type=int, required=True); a.add_argument("--browser", default="chromium")
    a.add_argument("--theme", default="dark"); a.add_argument("--width", type=int, default=1280); a.add_argument("--only")
    o, _ = a.parse_known_args(); fails = []
    with ui.Session(o.browser, testn=o.testn, theme=o.theme) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_viewport_size({"width": o.width, "height": 800}); time.sleep(1)
        for slug, kind, label in HOMES:
            if o.only and o.only != slug: continue
            s.open("drive")
            s.click_text("workspace:apps")
            tg = s.snapshot().get("targets") or {}
            if f"apps:{slug}" not in tg:
                print(f"SKIP {slug}: not offered"); s.key("Escape"); continue
            s.click_text(f"apps:{slug}"); time.sleep(1.5)
            tg = s.snapshot().get("targets") or {}
            if "kind:new" not in tg:
                fails.append(f"{slug}: no kind:new target"); continue
            x, y = tg["kind:new"][:2] if isinstance(tg["kind:new"], (list, tuple)) else (tg["kind:new"]["x"], tg["kind:new"]["y"])
            s.pg.screenshot(path=f"{s.outdir}/nb-{o.browser}-{o.theme}-{o.width}-{slug}.png", clip={"x": max(0, x - 100), "y": max(0, y - 30), "width": 200, "height": 60})
            s.click_text("kind:new")  # the library proves it was visible, uncovered, and that something changed
            print(f"PASS {slug} {label}: shown, clicked, screen changed", flush=True)
    print("FAILS:", fails or "none"); sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
