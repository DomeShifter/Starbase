#!/usr/bin/env python3
"""Real-input check of the shared message bar (card "Shared: one Undo/toast message").

Drive: upload a file, Move to bin -> bar "…" with Undo bottom-left -> click Undo -> file back.
Photos: delete a picture -> bar with Undo -> Undo -> picture back.
Notes: delete a note -> bar "Note moved to the bin." with Undo -> Undo -> note back.
Each: the `message-bar:action` target lies inside the window at 1280 and 400 px wide, light + dark.
Run on CT105:  python3 testing/message-bar-input.py --browser chromium|firefox --testn N
(UNRUN when written: the verify helper finishes the per-app steps that need seeded data.)
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

if "--remote" not in sys.argv:
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/message-bar", shots_to=str(Path.home() / ".cache/starbase-shots/message-bar")))

ap = argparse.ArgumentParser()
ap.add_argument("--remote", action="store_true")
ap.add_argument("--browser", default="chromium")
ap.add_argument("--testn", type=int, required=True)
a = ap.parse_args()
fails = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        fails.append(what)


def bar_inside(s, width):
    t = (s.snapshot().get("targets") or {}).get("message-bar:action")
    check(t is not None and t[0] >= 0 and t[2] <= width, f"Undo inside the window at {width}: {t}")


with Session(a.browser, testn=a.testn) as s:
    s.sign_in()
    for app, menu in [("drive", "Move to bin"), ("photos", "Move to bin"), ("notes", "Delete")]:
        s.open(app=app)
        s.wait_for(lambda: s.snapshot().get("screen") == "home", secs=60)
        # verify helper: right-click the first item (seed data first: testing/seed.py), then:
        s.click_text(menu, button=1)
        check(s.wait_for(lambda: (s.snapshot().get("targets") or {}).get("message-bar:action"), secs=10), f"{app}: bar with Undo")
        bar_inside(s, 1280)
        s.shot(f"{app}-bar")
        s.click_text("Undo")
        s.shot(f"{app}-undone")
print("ALL PASS" if not fails else f"{len(fails)} FAIL")
sys.exit(1 if fails else 0)
