#!/usr/bin/env python3
"""Real-input check of the house style gallery (card 139 step 1, house_kit.rs).

Opens `?gallery&test` (no sign-in needed), reads every piece's spot from the test hook's
`targets` (never guessed) and clicks: state buttons, a checkbox, a radio row, the switch,
the Remove icon on the second list row -> confirm in the row -> Remove -> snackbar with Undo.
Then types into the field and wheel-scrolls the page. Light and dark columns are both checked.
Run on CT105 for each browser:  python3 testing/house-gallery-input.py --browser chromium|firefox --testn N
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

if "--remote" not in sys.argv:
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/house-gallery", shots_to=str(Path.home() / ".cache/starbase-shots/sb139s1")))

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


with Session(a.browser, testn=a.testn) as s:
    s.open(path="/?gallery&test")
    snap = s.wait_for(lambda: (lambda x: x if x.get("screen") == "gallery" else None)(s.snapshot()), secs=120)
    check(snap is not None, "gallery screen shown")
    t = snap["targets"]
    pieces = [k for k in t if k.startswith("gallery:light:")]
    check(len(pieces) >= 20, f"light pieces with targets: {len(pieces)}")
    check(all(k.replace(":light:", ":dark:") in t for k in pieces), "every light piece also in the dark column")
    s.shot("gallery-rest")

    def click(name):
        x, y = s.snapshot()["targets"][name]
        if y > 700 or y < 60:  # off screen: wheel it to the middle first (targets move with the page)
            s.pg.mouse.move(600, 400)
            s.pg.mouse.wheel(0, y - 400)
            time.sleep(0.8)
            x, y = s.snapshot()["targets"][name]
        s.click_xy(x, y)
        return s.snapshot()

    for mode in ("light", "dark"):
        before = s.snapshot()["gallery"]
        g = click(f"gallery:{mode}:checkbox:1")["gallery"]
        check(g["checks"][1] != before["checks"][1], f"{mode}: checkbox 1 flips")
        g = click(f"gallery:{mode}:radio_row:2")["gallery"]
        check(g["radio"] == 2, f"{mode}: radio row 'Dark' picked (radio={g['radio']})")
        g = click(f"gallery:{mode}:switch")["gallery"]
        check(g["switch"] != before["switch"], f"{mode}: switch flips")
    g = click("gallery:light:list_row:1:remove")["gallery"]
    check(g["confirming"], "Remove icon turns the row into the confirm")
    snap = click("gallery:light:confirm_inline:confirm")
    check(snap["gallery"]["last"].endswith("confirm_inline:confirm"), "Remove in the row confirms")
    check((snap.get("snackbar") or {}).get("action") == "Undo", f"snackbar with Undo: {snap.get('snackbar')}")
    s.shot("gallery-snackbar")
    for st in ("disabled", "error"):
        g = click(f"gallery:state:{st}")["gallery"]
        check(g["state"] == st, f"state {st} forced")
        s.shot(f"gallery-{st}")
    click("gallery:state:rest")
    click("gallery:light:field")
    s.pg.keyboard.type("Reports")
    time.sleep(0.5)
    check(s.snapshot()["gallery"].get("field") == "Reports", f"typed text reached the field: {s.snapshot()['gallery'].get('field')}")
    s.shot("gallery-typed")
    y0 = s.snapshot()["targets"]["gallery:light:primary"][1]
    s.pg.mouse.move(600, 300)
    s.pg.mouse.wheel(0, 400)
    time.sleep(0.8)
    y1 = s.snapshot()["targets"]["gallery:light:primary"][1]
    check(y1 < y0, f"wheel scroll moves the page ({y0} -> {y1})")

print("RESULT", "FAIL" if fails else "PASS", fails)
sys.exit(1 if fails else 0)
