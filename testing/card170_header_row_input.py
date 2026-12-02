#!/usr/bin/env python3
# Last updated: 2026-12-02T07:36:37Z
"""Real-input check, card 170 mockup frames 4 and 9: the folder header keeps the chip and Share on its row at 960 and 640.
Seed first: testing/card170_seed.py (ada = server owner).
Usage: card170_header_row_input.py URL [--browser chromium|firefox]
Signs in as ada, opens Drive at My files (root) and checks, at 1280, 960 and 640 wide:
  1 the header row targets exist (drive:head:title, drive:scope:count, drive:head:chip, drive:share);
  2 Share sits on the same line as the count line and the chip (y within 6 px) at 1280, 960 and 640;
  3 Share is inside the files area (its centre x < window width - 24 margin - 30 half button);
  4 at 640 Share keeps its word (mockup frame 4) and the chip is one line (shot: looked at);
  5 a real click on Share at 960 opens the share dialog (a shot is taken; checked by looking);
  smoke: wheel-scroll the files, type into Search (the search text changes), Escape."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="light") as s:
        s.pg.set_default_navigation_timeout(90000)
        s.sign_in("ada"); s.open("drive", path="/?test")
        tg = lambda: s.snapshot("targets") or {}
        for w in (1280, 960, 640):
            s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(2.5)
            t = tg()
            need = ["drive:head:title", "drive:scope:count", "drive:head:chip", "drive:share"]
            miss = [k for k in need if k not in t]
            rec(f"{w} header targets", not miss, f"missing {miss}")
            if miss:
                continue
            sy, cy, ky = t["drive:share"][1], t["drive:head:chip"][1], t["drive:scope:count"][1]
            rec(f"{w} Share on the chip's line", abs(sy - cy) < 6, f"share y {sy} chip y {cy}")
            rec(f"{w} Share on the count line", abs(sy - ky) < 6, f"share y {sy} count y {ky}")
            rec(f"{w} Share inside the files area", t["drive:share"][0] < w - 54, f"x {t['drive:share'][0]}")
            s.shot(f"card170-header-row-{br}-{w}")
            if w == 960:
                s.click_xy(*t["drive:share"][:2]); time.sleep(1.5)
                s.shot(f"card170-header-row-share-dialog-{br}-960")
                s.pg.keyboard.press("Escape"); time.sleep(1)
                # smoke: wheel the files, type into Search
                s.pg.mouse.move(w * 0.6, 500); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
                before = (s.snapshot("home") or {}).get("search")
                if "drive:search" not in tg():
                    rec("smoke: Search box found", False, "no drive:search target"); continue
                s.click_text("drive:search"); time.sleep(0.5); s.pg.keyboard.type("tax", delay=60); time.sleep(1.5)
                after = (s.snapshot("home") or {}).get("search")
                rec("smoke search text changed", before != after, f"{before!r} -> {after!r}")
                # clear the search again, so the 640 pass sees the folder header, not search results
                s.click_text("drive:search"); time.sleep(0.4)
                for _ in range(len("tax") + 2): s.pg.keyboard.press("Backspace"); time.sleep(0.12)  # Ctrl+A did not select in egui (vD5)
                time.sleep(1.5)
                rec("smoke search cleared", not (s.snapshot("home") or {}).get("search"), repr((s.snapshot("home") or {}).get("search")))
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    if "--remote" in sys.argv:
        sys.exit(main())
    else:  # run on CT105 under xvfb (no playwright here); shots come back to ~/.cache/starbase-shots/c170-header-row
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170-header-row")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170-hdr-{os.getpid()}", pyname="p.py", shots_to=d))
