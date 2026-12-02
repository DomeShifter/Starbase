#!/usr/bin/env python3
# Last updated: 2026-12-01T19:00:13Z
"""Real-input check, card 170 (folder tree: last details from the mockup ~/.cache/mockups/card170-tree/).
Seed first: ~/.cache/starbase-venv/bin/python -I testing/seed.py --url <URL> --password adapassword --set dates --folder Holidays
 (plus a subfolder Holidays/Lake with pictures, an empty Drive folder "Scotland 2025", and a folder of another
 user shared with ada as VIEWER, owner name known).
Run: card170_tree_details.py http://<host>:<port> --browser chromium|firefox --app photos|drive [--width 1280|960|640]
     [--theme dark|light] [--viewer <folder path>] [--nosub <path>] [--scroll <path>] [--empty <folder path>]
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
    a = [x for x in sys.argv[1:] if x != "--remote"]  # ship_and_run puts --remote first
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
        pre = f"{p}:tree:row:"
        def rows():
            ks = [k for k in tg() if k.startswith(pre)]
            if not ks and w < 760:
                s.click_text(f"{p}:menu"); time.sleep(2)
                ks = [k for k in tg() if k.startswith(pre)]
            return ks
        def reveal(key):
            """Wheel the tree until the row's rect is inside the window (rows below "More folders below" are clipped)."""
            for _ in range(8):
                r = tg().get(key)
                fd = tg().get(f"{p}:tree:find")  # the tree list starts below Find a folder (rows above it are clipped)
                top = fd[1] + 50 if fd else 60
                if not r or top < r[1] < 800 - 40:  # targets are CENTRES [x, y]
                    return
                tr = tg().get(f"{p}:tree:row:" + (tree().get("rows") or [""])[0]) or [150, 450]
                s.pg.mouse.move(tr[0], 600); s.pg.mouse.wheel(0, 120 if r[1] >= 760 else -120); time.sleep(0.8)
        def shut():
            """Narrow windows: the tree lives in the menu drawer; close it so the content gets the clicks."""
            if w < 760 and any(k.startswith(pre) for k in tg()):
                s.pg.keyboard.press("Escape"); time.sleep(1.5)
                rec("narrow: menu drawer closed", not any(k.startswith(pre) for k in tg()), "tree rows still drawn")
        def open_path(path):
            """Expand each folder above `path` with its tree arrow, then click the row (real clicks)."""
            parts = path.split("/")
            for i in range(1, len(parts) + 1):
                sub = "/".join(parts[:i])
                hit = [k for k in rows() if k[len(pre):] == sub or k[len(pre):].endswith(":" + sub)]
                if not hit and i > 1:
                    # The parent did not open (first click right after load can land before the tree
                    # is ready): click its arrow once more, then look again.
                    par = [k for k in rows() if k.endswith(":" + "/".join(parts[:i - 1]))]
                    if par:
                        rid0 = par[0][len(pre):]
                        reveal(f"{p}:tree:toggle:{rid0}"); s.click_text(f"{p}:tree:toggle:{rid0}"); time.sleep(2)
                        hit = [k for k in rows() if k[len(pre):] == sub or k[len(pre):].endswith(":" + sub)]
                if not hit:
                    if i == len(parts):
                        return False
                    continue
                rid = hit[0][len(pre):]
                if i < len(parts):
                    if rid not in (tree().get("expanded") or []):
                        reveal(f"{p}:tree:toggle:{rid}")
                        s.click_text(f"{p}:tree:toggle:{rid}"); time.sleep(1.5)
                else:
                    # The row must really open: the header title names it (a click during a tree
                    # scroll animation can land on the wrong row); one retry, then report what is open.
                    for _ in range(2):
                        reveal(hit[0]); time.sleep(1); print("  click", hit[0], tg().get(hit[0]), flush=True); s.click_text(hit[0]); time.sleep(3)
                        if (head().get("title") or "") == parts[-1]:
                            break
                        hit = [k for k in rows() if k[len(pre):] == sub or k[len(pre):].endswith(":" + sub)] or hit
                    ok = (head().get("title") or "") == parts[-1]
                    if not ok:
                        s.shot(f"card170-{br}-{app}-{w}-{theme}-notopened"); print("  at", hit[0], tg().get(hit[0]), "title", head().get("title"), flush=True)
                    return ok
            return True
        if w < 760:
            s.click_text(f"{p}:menu"); time.sleep(2)
        t = tree()
        rec("tree snapshot present", bool(t), json.dumps(t)[:200])
        labels, ids = t.get("labels") or [], t.get("rows") or []
        rec("first row is My files with a count", bool(labels) and labels[0] == "My files" and ids and ids[0] in (t.get("counts") or {}),
            f"labels {labels[:4]} counts {t.get('counts')}")
        hol = opt("--holidays", "ada/Holidays")
        rec("opened the seeded folder by clicking the tree", open_path(hol), f"{hol} not in {rows()[:12]}"); shut()
        if (tree().get("scope") or "this") == "all" or "with subfolders ·" in (head().get("count") or ""):
            s.click_text(f"{p}:scope:this"); time.sleep(3)
        h = head()
        rec("head snapshot present", bool(h), json.dumps(h))
        c = h.get("count") or ""
        rec("both numbers, this folder first", "in this folder ·" in c and "with subfolders" in c, c)
        s.click_text(f"{p}:scope:all"); time.sleep(3)
        c = head().get("count") or ""
        rec("switch flips the order", "with subfolders ·" in c and c.endswith("in this folder"), c)
        s.click_text(f"{p}:scope:this"); time.sleep(2)
        if opt("--nosub", None):
            rec("opened the no-subfolder folder", open_path(opt("--nosub", "")), opt("--nosub", "")); shut()
            c = head().get("count") or ""
            rec("no subfolders: one number", bool(c) and "subfolders" not in c and "·" not in c, c)
            if app == "photos":
                s.shot(f"card170-{br}-{app}-{w}-{theme}-nosub")
        if opt("--empty", None):
            rec("opened the empty folder", open_path(opt("--empty", "")), opt("--empty", "")); shut()
            h = head(); rec("empty: chip Empty, no count", h.get("chip") == "Empty" and not h.get("count"), json.dumps(h))
            s.shot(f"card170-{br}-{app}-{w}-{theme}-empty")
        if opt("--scroll", None):
            rec("opened the folder to scroll", open_path(opt("--scroll", "")), f'{opt("--scroll", "")} not in {rows()[:12]}'); shut()
        if app == "photos":
            # targets are tile CENTRES [x, y]; target_sizes gives each tile's [w, h] (real rects, no box maths).
            sz = s.snapshot("target_sizes") or {}
            grid = [(v, sz.get(k)) for k, v in tg().items() if k.startswith("photos:tile:")]
            rec("photos: tile sizes present", bool(grid) and all(z for _, z in grid), f"{len(grid)} tiles")
            ys = {}
            for c, z in grid:
                if z and 0 < c[1] < 800:
                    ys.setdefault(round(c[1] / 4), []).append(z[1])
            hs = [statistics.median(v) for v in ys.values()]
            per = [len(v) for v in ys.values()]
            # 960: the mockup notes measure 122-159 px there (justified rows of mixed shapes), target about 140
            band = (115, 127) if w >= 1100 else (122, 159) if w >= 900 else (0, 999)
            m = statistics.median(hs) if hs else 0
            rec(f"median row height in {band}", band[0] <= m <= band[1], f"median {m:.0f}, per row {per}")
            if w >= 1100:  # card 170: about 5 to 6 whole pictures across at 1280
                full = sorted(per)[len(per) // 2] if per else 0
                rec("about 5-6 pictures per row", 4 <= full <= 7, f"per row {per}")
        # Smoke: type into Find a folder, wheel-scroll the main content (both must take effect).
        if w >= 760:
            s.click_text(f"{p}:tree:find"); s.pg.keyboard.type("Lak", delay=30); time.sleep(1)
            rec("smoke: typing reached Find a folder", tree().get("find") == "Lak", tree().get("find"))
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        items = sorted(k for k in tg() if k.startswith("item:"))
        key = "photos:tile:0" if app == "photos" else (items[0] if items else "item:<none in the folder>")
        r0 = tg().get(key)
        if not r0:
            s.shot(f"card170-{br}-{app}-{w}-{theme}-noitem")
            rec("smoke: content item present", False, f"{key}; targets {sorted(tg())[:30]}")
        else:
            s.click_text(key) if app == "drive" else None
            s.pg.keyboard.press("Escape") if app == "drive" else None
            s.shot(f"card170-{br}-{app}-{w}-{theme}")
            s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            r1 = tg().get(key)
            rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
        if opt("--viewer", None):
            # View-only needs a plain user (ada owns the server and may change everything).
            s.sign_in(opt("--viewer-user", "bob")); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
            if w < 760:
                s.click_text(f"{p}:menu"); time.sleep(2)
            rec("opened the viewer folder", open_path(opt("--viewer", "")), opt("--viewer", "")); shut()
            h = head()
            rec("viewer: owner in count", " · owner " in (h.get("count") or ""), h.get("count"))
            rec("viewer: reason", h.get("reason") == "Only people who can change this folder can share it", h.get("reason"))
            rec("viewer: note", (h.get("note") or "").startswith("You can view this folder. To add or change files, ask "), h.get("note"))
            s.shot(f"card170-{br}-{app}-{w}-{theme}-viewer")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
