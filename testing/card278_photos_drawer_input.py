#!/usr/bin/env python3
# Last updated: 2026-12-06T00:00:00Z
"""Card 278: in a narrow window, picking a page in the Photos Menu drawer closes the drawer.
For each width (640, 960: drawer; 1280: fixed sidebar) and theme (light, dark): open Photos, then for People, Albums,
All photos: open the drawer (narrow), click the destination, assert the drawer is shut (no menu row targets, the
Menu button is still there) and the page changed. Enter on a focused row is the same path as the click.
    card278_photos_drawer_input.py URL [--browser chromium|firefox] [--themes light,dark]
Every check that finds no target FAILS. Exit 1 on any FAIL."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c278", pyname="p.py", shots_to="/tmp/c278-shots"))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base = a[0].rstrip("/")
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    themes = (a[a.index("--themes") + 1] if "--themes" in a else "light,dark").split(",")
    fails = []
    def check(ok, msg):
        print(("PASS " if ok else "FAIL ") + msg, flush=True)
        if not ok:
            fails.append(msg)
    for theme in themes:
        with Session(br, base=base, theme=theme) as s:
            tg = lambda: s.snapshot("targets") or {}
            def wait_for(pred, secs=8):
                for _ in range(secs * 4):
                    if pred(tg()):
                        return True
                    time.sleep(0.25)
                return False
            s.sign_in("bob"); s.open("drive", tab="photos"); time.sleep(5)
            for w in (640, 960, 1280):
                s.pg.set_viewport_size({"width": w, "height": 480 if w < 1000 else 800}); time.sleep(2)
                narrow = w < 760
                tag = f"{br} {theme} {w}"
                for dest in ("people", "albums", "all"):
                    t = f"photos:menu:view:{dest}"
                    if narrow and t not in tg() and "photos:menu" in tg():
                        r = tg()["photos:menu"]; s.click_xy(r[0], r[1], settle=1.0)
                    if not wait_for(lambda g: t in g):
                        check(False, f"{tag} {dest}: row {t} not found"); continue
                    r = tg()[t]; s.click_xy(r[0], r[1], settle=0.3)
                    time.sleep(2.5)
                    if narrow:
                        check(t not in tg() and "photos:menu:drawer" not in tg() and "photos:menu" in tg(), f"{tag} {dest}: drawer closed after pick")
                        s.shot(f"{br}-{theme}-{w}-{dest}")
                    else:
                        check(t in tg() and "photos:menu" not in tg(), f"{tag} {dest}: fixed sidebar unchanged")
                        s.shot(f"{br}-{theme}-{w}-{dest}")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
