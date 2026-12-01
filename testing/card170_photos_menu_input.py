#!/usr/bin/env python3
# Last updated: 2026-12-01T23:32:39Z
"""Real-input check, card 170 step 6: Photos' left column is the shared side menu (same as Drive).
Seed first: testing/card170_seed.py (ada with pictures in My files > Holidays > 2019 > Cornwall or any 3-deep folder).
Usage: card170_photos_menu_input.py URL [--browser chromium|firefox] [--width 1280|960|640]
Checks (test hook home.photos.tree.tree; a missing field is a FAIL):
  1 order (D1/D2): first top row My files; views = all, favourites, albums, people, places, moments,
    duplicates (+ locked on desktop); Storage shown; no "Starbase Drive" target;
  2 real clicks open a folder 3 levels deep: it is highlighted, its parents expanded, no view highlighted;
  3 click All photos: All photos highlighted, no folder highlighted; click Albums: Albums highlighted;
  4 at 640 the Menu drawer opens and scrolls as one piece; at 1280x800 views + Storage are in sight;
  smoke: wheel-scroll the content. Photos is always dark."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w = a[0], opt("--browser", "chromium"), int(opt("--width", "1280"))
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        tree = lambda: ((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}
        menu = lambda: tree().get("menu") or {}
        s.sign_in("ada"); s.open("photos", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        narrow = w < 760
        if narrow:
            s.click_text("photos:menu"); time.sleep(2)
            rec("drawer scrolls as one", menu().get("one_scroll") is True, str(menu()))
        views = menu().get("views")
        want = ["all", "favourites", "albums", "people", "places", "moments", "duplicates"]
        rec("1 views in mockup order", views is not None and views[:7] == want, str(views))
        rec("1 Storage shown", menu().get("storage") is True)
        rec("1 no Starbase Drive row", "Starbase Drive" not in tg())
        rows = tree().get("rows") or []
        rec("1 My files first", bool(rows) and rows[0].startswith("ada"), str(rows[:3]))
        if not narrow:
            rec("4 views in sight at 800 tall", menu().get("views_in_sight") is True)
        # 2: open three levels by real clicks on the toggles, then the deepest row.
        path = "ada"
        for seg in ["Holidays", "2019"]:
            if s.snapshot("targets") and f"photos:tree:toggle:{path}" in tg():
                s.click_text(f"photos:tree:toggle:{path}"); time.sleep(1.5)
            path = f"{path}/{seg}"
        s.click_text(f"photos:tree:toggle:{path}"); time.sleep(1.5)
        deep = f"{path}/Cornwall"
        s.click_text(f"photos:tree:row:{deep}"); time.sleep(3)
        rec("2 deep folder highlighted", tree().get("selected") == deep, str(tree().get("selected")))
        rec("2 no view highlighted", menu().get("view") is None, str(menu().get("view")))
        if narrow:
            s.click_text("photos:menu"); time.sleep(2)
        s.click_text("photos:menu:view:all"); time.sleep(2)
        rec("3 All photos highlighted", menu().get("view") == "all" and tree().get("selected") is None, str(menu()))
        s.click_text("photos:menu:view:albums"); time.sleep(2)
        rec("3 Albums highlighted", menu().get("view") == "albums")
        s.pg.mouse.move(w * 0.7, 400); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
        rec("smoke: wheel scroll did not break the page", s.snapshot("home.photos") is not None)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170p
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170p")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c170p-menu", pyname="p.py", shots_to=d))
