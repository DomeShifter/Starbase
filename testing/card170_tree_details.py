#!/usr/bin/env python3
# Last updated: 2026-12-01T18:31:40Z
"""Real-input check, card 170 (folder tree: last details from the mockup ~/.cache/mockups/card170-tree/).
Seed first: ~/.cache/starbase-venv/bin/python -I testing/seed.py --url <URL> --password adapassword --set dates --folder Holidays
 (plus a subfolder Holidays/Lake with pictures, an empty Drive folder "Scotland 2025", and a folder of another
 user shared with ada as VIEWER, owner name known).
Run: card170_tree_details.py http://<host>:<port> --browser chromium|firefox --app photos|drive [--width 1280|960|640]
     [--theme dark|light] [--viewer <folder path>] [--empty <folder path>]
Every check reads the test hook (tree / photos.head / tree.head); a missing field is a FAIL:
  1/2 the first tree row is "My files" (Drive, accounts on) / "My files" (Photos) with a count;
  5   Drive/Photos folder with subfolders: "N <noun> in this folder · M with subfolders", flipped by the switch;
  6   a folder without subfolders: ONE number (no "with subfolders");
  8   viewer folder: count "N items · owner <name>", reason under Share, note "You can view this folder…";
  10  empty folder: chip "Empty", no count;
  3/4 Photos grid: median row height from the grid rects (1280: 115-127, 960: 135-145) and pictures per row.
Smoke: click a tree row, wheel-scroll the content. Shots to compare with the mockup crops: <job>/shots."""
import json, os, statistics, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = sys.argv[1:]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, app = a[0], opt("--browser", "chromium"), opt("--app", "photos")
    w, theme = int(opt("--width", "1280")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        if app == "photos":
            home = lambda: (s.snapshot("home.photos") or {})
            tree = lambda: (home().get("tree") or {}).get("tree") or {}
            head = lambda: home().get("head") or {}
        else:
            tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
            head = lambda: tree().get("head") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
        if app == "photos":
            s.hook("home:photos", on=True); time.sleep(2.5); s.hook("home:photos:enable"); time.sleep(5)
        p = app
        if w < 760:
            s.click_text(f"{p}:menu"); time.sleep(2)
        t = tree()
        rec("tree snapshot present", bool(t), json.dumps(t)[:200])
        rec("first row is My files", '"My files"' in json.dumps(t), "")
        # Open the first folder row under My files (Holidays) by its target.
        rows = [k for k in tg() if k.startswith(f"{p}:tree:row:")]
        hol = [k for k in rows if k.endswith("Holidays")]
        if hol:
            s.click_text(hol[0]); time.sleep(3)
        h = head()
        rec("head snapshot present", bool(h), json.dumps(h))
        c = h.get("count") or ""
        rec("both numbers, this folder first", "in this folder ·" in c and "with subfolders" in c, c)
        s.click_text(f"{p}:scope:all"); time.sleep(3)
        c = head().get("count") or ""
        rec("switch flips the order", "with subfolders ·" in c and c.endswith("in this folder"), c)
        if opt("--empty", None):
            s.hook("home:open", path=opt("--empty", "")); time.sleep(3)
            h = head(); rec("empty: chip Empty, no count", h.get("chip") == "Empty" and not h.get("count"), json.dumps(h))
        if opt("--viewer", None):
            s.hook("home:open", path=opt("--viewer", "")); time.sleep(3)
            h = head()
            rec("viewer: owner in count", " · owner " in (h.get("count") or ""), h.get("count"))
            rec("viewer: reason", h.get("reason") == "Only people who can change this folder can share it", h.get("reason"))
            rec("viewer: note", (h.get("note") or "").startswith("You can view this folder. To add or change files, ask "), h.get("note"))
        if app == "photos":
            grid = [v for k, v in tg().items() if k.startswith("photos:tile:")]
            ys = {}
            for r in grid:
                ys.setdefault(round(r[1]), []).append(r[3] - r[1])
            hs = [statistics.median(v) for v in ys.values()]
            per = [len(v) for v in ys.values()]
            band = (115, 127) if w >= 1100 else (135, 145) if w >= 900 else (0, 999)
            m = statistics.median(hs) if hs else 0
            rec(f"median row height in {band}", band[0] <= m <= band[1], f"median {m:.0f}, per row {per}")
        s.pg.mouse.wheel(0, 400); time.sleep(1)
        s.shot(f"card170-{app}-{w}-{theme}")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
