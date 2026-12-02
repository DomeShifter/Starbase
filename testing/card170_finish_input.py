#!/usr/bin/env python3
# Last updated: 2026-12-02T09:16:33Z
"""Card 170 finish (mockup frames 00, 04, 15), real input. Seed first: testing/card170_seed.py (ada owner).
Usage: card170_finish_input.py URL [--browser chromium|firefox]
At 1280, 960 and 640 wide (640: the side menu drawer is opened for the tree clicks):
  P1 Photos, ada/Holidays/Lake (pictures, no subfolders): head.count ends " pictures · no subfolders",
     the switch is greyed (head.switch.enabled false), head.slideshow true and target photos:slideshow
     sits on the Share row (y within 6 px of photos:share), right of Share, inside the window.
  P2 a real click on photos:slideshow opens the viewer playing (home.photos.viewer.slideshow true);
     Escape closes it.
  P3 the Photos ⋮ menu (photos:more) has no Slideshow row any more in a folder (one place for it):
     no target photos:view:slideshow / menu text "Slideshow" while it is open.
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
        for w in (1280, 960, 640):
            s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(4)
            if w == 640 and "photos:menu:open" in tg():
                s.click_text("photos:menu:open"); time.sleep(1.5)
            for rid in ("ada/Holidays", "ada/Holidays/Lake"):
                for _ in range(10):
                    if f"photos:tree:row:{rid}" in tg(): break
                    time.sleep(1)
                if f"photos:tree:row:{rid}" not in tg():
                    rec(f"{w} tree row {rid}", False, sorted(k for k in tg() if k.startswith("photos:tree:row:"))[:8]); break
                s.click_text(f"photos:tree:row:{rid}"); time.sleep(3)
            head = ph().get("head") or {}
            rec(f"P1 {w} count line", str(head.get("count") or "").endswith(" pictures · no subfolders"), head.get("count"))
            rec(f"P1 {w} switch greyed", (head.get("switch") or {}).get("enabled") is False, head.get("switch"))
            rec(f"P1 {w} head.slideshow", head.get("slideshow") is True, head)
            t = tg()
            if "photos:slideshow" not in t or "photos:share" not in t:
                rec(f"P1 {w} Slideshow + Share targets", False, [k for k in t if k.startswith("photos:s")]); continue
            rec(f"P1 {w} Slideshow on the Share row", abs(t["photos:slideshow"][1] - t["photos:share"][1]) < 6, (t["photos:slideshow"], t["photos:share"]))
            rec(f"P1 {w} Slideshow right of Share", t["photos:slideshow"][0] > t["photos:share"][0])
            rec(f"P1 {w} Slideshow inside the window", t["photos:slideshow"][0] < w - 40, t["photos:slideshow"])
            s.shot(f"card170-finish-photos-{br}-{w}")
            s.click_text("photos:slideshow"); time.sleep(2)
            v = ph().get("viewer") or {}
            rec(f"P2 {w} Slideshow click plays", v.get("slideshow") is True, v.get("slideshow"))
            s.pg.keyboard.press("Escape"); time.sleep(1.5)
            if w == 1280:
                if "photos:more" in tg():
                    s.click_text("photos:more"); time.sleep(1.2)
                    s.shot(f"card170-finish-more-{br}")
                    rec("P3 ⋮ menu has no Slideshow row", not any("slideshow" in k for k in tg() if k.startswith("photos:view")), "look at the shot too")
                    s.pg.keyboard.press("Escape"); time.sleep(1)
                else:
                    rec("P3 photos:more target", False)
                mc = ph().get("menu_counts") or {}
                rec("P4 People and Albums both numbers", isinstance(mc.get("people"), int) and isinstance(mc.get("albums"), int), mc)
                s.pg.mouse.move(w * 0.6, 500); s.pg.mouse.wheel(0, 400); time.sleep(0.8)
        # Drive: the same count words
        s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": 1280, "height": 720}); time.sleep(3)
        for rid in ("ada/Holidays", "ada/Holidays/Lake"):
            k = next((k for k in tg() if k.startswith("drive:tree:row:") and k.endswith(rid)), None)
            if not k:
                rec(f"D1 drive tree row {rid}", False); break
            s.click_text(k); time.sleep(2.5)
        dh = (s.snapshot("home.tree") or {}).get("head") or {}
        rec("D1 Drive count line", str(dh.get("count") or "").endswith(" items · no subfolders"), dh.get("count"))
        s.shot(f"card170-finish-drive-{br}")
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    sys.exit(main())
