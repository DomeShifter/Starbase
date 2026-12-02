#!/usr/bin/env python3
# Last updated: 2026-12-02T09:42:00Z
"""Card 170 finish (mockup frames 00, 04, 15), real input. Seed first: testing/card170_seed.py (ada owner).
Usage: card170_finish_input.py URL [--browser chromium|firefox]
At 1280, 960 and 640 wide (640: the side menu drawer is opened for the tree clicks):
  P1 Photos, ada/Holidays/Lake (pictures, no subfolders): head.count ends " pictures · no subfolders",
     the switch is greyed (head.switch.enabled false), head.slideshow true, Share inside the window.
     1280: photos:slideshow sits on the Share row, right of Share, not past the window
     (head.slideshow_in_menu false). Narrower, where the row has no room (measured, mockup frame 06):
     no photos:slideshow on the row, head.slideshow_in_menu true.
  P2 Slideshow (the row button, or the ⋮ menu's "Slideshow" row when it left the row) opens the
     viewer playing with its strip (home.photos.viewer.slideshow true); Escape closes it.
  P3 at 1280 the Photos ⋮ menu (photos:more) has no Slideshow row while the row has the button.
  P4 side menu counts: home.photos.menu_counts.people and .albums are both numbers once loaded
     (0 shows as 0 for both, never one blank and one "0").
  D1 Drive, ada/Holidays/Lake: drive head.count ends " items · no subfolders" (same words as Photos).
  smoke: wheel-scroll the grid, type into the search box and clear it.
A missing key/target is a FAIL (no silent passes)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        s.pg.set_default_navigation_timeout(90000)
        tg = lambda: s.snapshot("targets") or {}
        ph = lambda: s.snapshot("home.photos") or {}
        s.sign_in("ada")
        def fclip(p):
            c, z = tg().get(f"{p}:menu:folders"), (s.snapshot("target_sizes") or {}).get(f"{p}:menu:folders")
            return (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4) if c and z else None
        def pick(p):  # the user's own copy (m:), never Everyone's files (e:)
            rows = [k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith("ada/Holidays/Lake")]
            return ([k for k in rows if ":row:m:" in k] or [k for k in rows if ":row:e:" not in k] or [None])[0]
        def open_lake(p):
            for _ in range(15):
                if any(k.startswith(f"{p}:tree:row:") for k in tg()): break
                time.sleep(1)
            for part in ("ada", "ada/Holidays"):
                if pick(p): break
                # Already open (My files opens itself): a toggle click would CLOSE it again.
                if any(k.startswith(f"{p}:tree:row:") and f":{part}/" in k for k in tg()): continue
                for _ in range(8):  # the arrow is drawn once the folder's subfolders are known
                    if any(k.startswith(f"{p}:tree:toggle:") and k.endswith(":" + part) for k in tg()): break
                    time.sleep(1)
                tog = next((k for k in tg() if k.startswith(f"{p}:tree:toggle:") and k.endswith(":" + part)), None)
                # Drive names its rows drive:tree:row:m:ada and may draw no toggle: opening the row
                # (the user's own copy, m:) shows its subfolders too.
                tog = tog or next((k for k in tg() if k == f"{p}:tree:row:m:{part}"), None) or next((k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith(":" + part) and ":row:e:" not in k), None)
                if tog: s.click_text(tog, clip=fclip(p)); time.sleep(1.5)
            row = pick(p)
            if not row: return None
            s.click_text(row, clip=fclip(p)); time.sleep(3)
            return row
        for w in ((1280, 960, 640) if '--only-drive' not in a else ()):
            s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(4)
            if w == 640 and "photos:menu" in tg():
                s.click_text("photos:menu"); time.sleep(2)
            if not open_lake("photos"):
                rec(f"{w} open ada/Holidays/Lake", False, sorted(k for k in tg() if ":tree:" in k)[:10])
            head = ph().get("head") or {}
            rec(f"P1 {w} count line", str(head.get("count") or "").endswith(" pictures · no subfolders"), head.get("count"))
            rec(f"P1 {w} switch greyed", (head.get("switch") or {}).get("enabled") is False, head.get("switch"))
            rec(f"P1 {w} head.slideshow", head.get("slideshow") is True, head)
            t = tg()
            share = t.get("photos:share")
            rec(f"P1 {w} Share inside the window", bool(share) and share[0] < w - 30, share)
            in_menu = head.get("slideshow_in_menu")
            rec(f"P1 {w} slideshow_in_menu known", in_menu in (True, False), head)
            if w == 1280:
                rec("P1 1280 Slideshow on the row (button)", in_menu is False and "photos:slideshow" in t, in_menu)
            if "photos:slideshow" in t and share:
                sl, sz = t["photos:slideshow"], (s.snapshot("target_sizes") or {}).get("photos:slideshow") or [0, 0]
                rec(f"P1 {w} Slideshow on the Share row", abs(sl[1] - share[1]) < 6, (sl, share))
                rec(f"P1 {w} Slideshow right of Share", sl[0] > share[0])
                rec(f"P1 {w} Slideshow not past the window", sl[0] + sz[0] / 2 <= w, (sl, sz))
            s.shot(f"card170-finish-photos-{br}-{w}")
            if in_menu is False and "photos:slideshow" in t:
                s.click_text("photos:slideshow"); time.sleep(2)
            else:  # mockup frame 06: no room on the row, Slideshow is the ⋮ menu's last row
                rec(f"P1 {w} no Slideshow target on the row", "photos:slideshow" not in t)
                if "photos:more" not in t:
                    rec(f"P3 {w} photos:more target", False); continue
                s.click_text("photos:more"); time.sleep(1.2)
                s.shot(f"card170-finish-more-{br}-{w}")
                s.click_text("Slideshow"); time.sleep(2)
            v = ph().get("viewer") or {}
            rec(f"P2 {w} Slideshow plays", v.get("slideshow") is True, v.get("slideshow"))
            s.pg.keyboard.press("Escape"); time.sleep(1.5)
            if w == 1280:
                if "photos:more" in tg():
                    s.click_text("photos:more"); time.sleep(1.2)
                    s.shot(f"card170-finish-more-{br}")
                    rec("P3 ⋮ menu has no Slideshow row while the row has it", not any("slideshow" in k for k in tg() if k.startswith("photos:view")), "look at the shot too")
                    s.pg.keyboard.press("Escape"); time.sleep(1)
                else:
                    rec("P3 photos:more target", False)
                mc = ph().get("menu_counts") or {}
                rec("P4 People and Albums both numbers", isinstance(mc.get("people"), int) and isinstance(mc.get("albums"), int), mc)
                # smoke (Lake, 24 pictures): wheel, click a picture, type in the search box; each asserted.
                vis = lambda: sorted((k, tuple(v) if isinstance(v, list) else str(v)) for k, v in tg().items() if k.startswith("photos:tile:"))
                before = vis() or None
                s.pg.mouse.move(w * 0.6, 500); s.pg.mouse.wheel(0, 900); time.sleep(1.5)
                after = vis() or None
                rec("smoke: wheel scrolled the grid", before is not None and after is not None and after != before, f"{len(before or [])} tiles before")
                tiles = sorted(k for k in tg() if k.startswith("photos:tile:"))
                rec("smoke: tiles in sight after the wheel", bool(tiles))
                if tiles:
                    s.click_text(tiles[0]); time.sleep(2)
                    rec("smoke: clicking a picture opens it", bool(ph().get("viewer")), tiles[0])
                    s.pg.keyboard.press("Escape"); time.sleep(1.5)
                s.click_text("workspace:search"); s.pg.keyboard.type("zz"); time.sleep(2)
                rec("smoke: typed into search", ph().get("query") == "zz", ph().get("query"))
                s.pg.keyboard.press("Escape"); s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        # Drive: the same count words
        s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(3)
        s.hook("home:photos", on=False); time.sleep(2)
        lake_d = open_lake("drive")
        if not lake_d:  # probe: which folders Drive knows and which rows are open
            ht = s.snapshot("home") or {}
            print("PROBE folders", [f.get("path") for f in ht.get("folders") or []][:20], "tree", {k: (ht.get("tree") or {}).get(k) for k in ("rows", "expanded", "selected")}, flush=True)
        rec("D1 open Lake in Drive", lake_d, [fclip("drive"), sorted(k for k in tg() if k.startswith("drive:tree:") and ":s:" not in k)])
        dh = (s.snapshot("home.tree") or {}).get("head") or {}
        rec("D1 Drive count line", str(dh.get("count") or "").endswith(" items · no subfolders"), dh.get("count"))
        s.shot(f"card170-finish-drive-{br}")
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    if "--remote" in sys.argv:
        sys.exit(main())
    import starbase_ui as ui
    d = os.path.expanduser("~/.cache/starbase-shots/c170-finish")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170-finish-{os.getpid()}", pyname="p.py", shots_to=d))
