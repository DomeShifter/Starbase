#!/usr/bin/env python3
# Last updated: 2026-12-02T01:58:26Z
"""Real-input check, card 170 step 6: Photos' left column is the shared side menu (same as Drive).
Seed first: testing/card170_seed.py (ada with pictures in My files > Holidays > 2019 > Cornwall or any 3-deep folder).
Usage: card170_photos_menu_input.py URL [--browser chromium|firefox] [--width 1280|960|640]
Checks (test hook home.photos.tree.tree; a missing field is a FAIL):
  1 order (D1/D2): first top row My files; views = all, favourites, albums, people, places, moments,
    duplicates (+ locked on desktop); Storage shown; no "Starbase Drive" target;
  2 real clicks open a folder 3 levels deep: it is highlighted, its parents expanded, no view highlighted;
  3 click All photos: All photos highlighted, no folder highlighted; click Albums: Albums highlighted;
  4 at 640 the Menu drawer opens and scrolls as one piece; at 1280x800 views + Storage are in sight;
  5 shared-with-me rows ("From bob · Can view"); Everyone's files for the owner (ada), none for bob;
  6 long name is cut ("…") with its count kept; 12 top-level folders: Find a folder + views + Storage in sight;
  8 bob's view-only folder: "Can view" chip, a note naming bob, Share greyed with its reason; empty folder says Empty;
  11 Pictures-only account (cara, old single Photos folder): API says photos_mode only, My files first with Pictures under it;
  links: the My files row (was the Starbase Drive tab) opens the picture folders;
  smoke: click the content, type in the search box, wheel-scroll; each must take effect. Photos is always dark.
All folders come from card170_seed.py (run once per fresh server): ada/Holidays/2019/Cornwall with a picture,
bob shares "Bob trip" (with a picture) view-only + 11 folders (one long-named) -> 12+ top-level rows. This script only adds cara."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session
from urllib.parse import quote


def api(s, method, path, body=None):
    """Signed-in API call through the browser context (shares the session cookie)."""
    r = s.ctx.request.fetch(s.base.rstrip("/") + "/" + path, method=method, data=json.dumps(body) if body is not None else None,
                            headers={"content-type": "application/json"} if body is not None else {})
    try: return r.json()
    except Exception: return {}


def menu_click(s, key):
    """Click a side-menu row: wheel-scroll the FOLDER PART (not the page centre) until the row is in it, then re-read
    the spot until two reads agree (the scroll eases), so the click never lands on a stale rect."""
    H = s.pg.evaluate("innerHeight"); clip = (0, 130, 270, int(H * 0.55))
    s.reach(key, clip, tries=40); time.sleep(1)
    prev = None
    for _ in range(6):
        cur = s.reach(key, clip)
        if cur == prev: break
        prev = cur; time.sleep(0.5)
    s.click_xy(*cur)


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
        s.sign_in("ada")
        api(s, "POST", "api/users", {"username": "cara", "name": "Cara", "password": "carapassword"})
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        narrow = w < 760
        if narrow:
            s.click_text("photos:menu"); time.sleep(2)
            rec("drawer scrolls as one", menu().get("one_scroll") is True, str(menu()))
            s.shot(f"{br}-{w}-drawer")
        views = menu().get("views")
        want = ["all", "favourites", "albums", "people", "places", "moments", "duplicates"]
        rec("1 views in mockup order", views is not None and views[:7] == want, str(views))
        rec("1 Storage shown", menu().get("storage") is True)
        rec("1 no Starbase Drive row", "Starbase Drive" not in tg())
        rows = tree().get("rows") or []
        rec("1 My files first", bool(rows) and rows[0].startswith("ada"), str(rows[:3]))
        labels, notes, rows = tree().get("labels") or [], tree().get("notes") or [], tree().get("rows") or []
        rec("1 My files label first", labels[:1] == ["My files"], str(labels[:3]))
        rec("5 shared-with-me row says From bob · Can view (before opening)", any("bob" in n.lower() and "Can view" in n for n in notes), str(notes))
        rec("5 owner sees Everyone's files after a gap, All accounts", "Everyone's files" in labels and tree().get("gap") is True and "All accounts" in notes, str(labels))
        long_id = next((r for r, l in zip(rows, labels) if l.startswith("A very long")), None)
        rec("6 long name cut, count kept", long_id is not None and long_id in (tree().get("cut_rows") or []), str(tree().get("cut_rows")))
        if not narrow:
            rec("6 Find a folder shown with 12+ top folders", "photos:tree:find" in tg(), "")
            rec("4 views in sight at 800 tall", menu().get("views_in_sight") is True)
        # 2: open three levels by real clicks on the toggles, then the deepest row.
        path = "ada"
        for seg in ["Holidays", "2019"]:
            if s.snapshot("targets") and f"photos:tree:toggle:{path}" in tg():
                s.click_text(f"photos:tree:toggle:{path}"); time.sleep(1.5)
            path = f"{path}/{seg}"
        s.click_text(f"photos:tree:toggle:{path}"); time.sleep(1.5)
        deep = f"{path}/Cornwall"
        menu_click(s, f"photos:tree:row:{deep}"); time.sleep(3)
        rec("2 deep folder highlighted", tree().get("selected") == deep, str(tree().get("selected")))
        rec("2 no view highlighted", menu().get("view") is None, str(menu().get("view")))
        s.shot(f"{br}-{w}-deep")
        if narrow:
            s.click_text("photos:menu"); time.sleep(2)
        s.click_text("photos:menu:view:all"); time.sleep(2)
        rec("3 All photos highlighted", menu().get("view") == "all" and tree().get("selected") is None, str(menu()))
        s.shot(f"{br}-{w}-all")
        s.click_text("photos:menu:view:albums"); time.sleep(2)
        rec("3 Albums highlighted", menu().get("view") == "albums")
        head = lambda: (s.snapshot("home.photos") or {}).get("head") or {}
        def open_row(rid):
            if narrow and f"photos:tree:row:{rid}" not in tg():
                s.click_text("photos:menu"); time.sleep(2)
            if f"photos:tree:row:{rid}" not in tg():
                return False
            menu_click(s, f"photos:tree:row:{rid}"); time.sleep(3); return True
        shared = next((r for r, n in zip(tree().get("rows") or [], tree().get("notes") or []) if "bob" in n.lower()), None)
        rec("8 open bob's folder", shared is not None and open_row(shared), str(shared))
        h = head(); s.shot(f"{br}-{w}-viewonly")
        rec("8 view-only: Can view chip, note names bob, Share greyed with reason", h.get("chip") == "Can view" and "bob" in (h.get("note") or "").lower() and bool(h.get("reason")), str(h))
        rec("empty folder says Empty", open_row("ada/Scotland 2025") and head().get("chip") == "Empty", str(head()))
        s.shot(f"{br}-{w}-empty")
        rec("count line has both counts", open_row("ada/Holidays") and "with subfolders" in (head().get("count") or "") and "in this folder" in (head().get("count") or ""), str(head()))
        rec("links: My files row opens the picture folders", open_row("ada") and tree().get("selected") == "ada" and (s.snapshot("home.photos") or {}).get("total", 0) > 0, str(tree().get("selected")))
        s.shot(f"{br}-{w}-myfiles")
        # smoke: in a Photos folder with pictures (My files itself is not a Photos folder in the seed).
        rec("smoke: Holidays opened for the smoke", open_row("ada/Holidays") and tree().get("selected") == "ada/Holidays", str(tree().get("selected")))
        r0 = s.snapshot("home.photos") or {}
        s.click_text("workspace:search"); s.pg.keyboard.type("zz"); time.sleep(2)
        rec("smoke: typed into search", (s.snapshot("home.photos") or {}).get("query") == "zz", str((s.snapshot("home.photos") or {}).get("query")))
        s.pg.keyboard.press("Escape"); s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        tiles = [k for k in tg() if k.startswith("photos:tile:")]
        rec("smoke: tiles to click", bool(tiles), str(len(tiles)))
        vis = lambda: sorted((k, tuple(v) if isinstance(v, list) else str(v)) for k, v in tg().items() if k.startswith("photos:tile:"))
        before = vis() or None  # tile targets and their rects: a scroll moves them
        s.pg.mouse.move(w * 0.7, 500); s.pg.mouse.wheel(0, 900); time.sleep(1.5)
        after = vis() or None
        rec("smoke: wheel scrolled the content", before is not None and after is not None and after != before, f"{len(before or [])} tiles before")
        if tiles:
            s.click_text(sorted(tiles)[0]); time.sleep(2)
            rec("smoke: clicking a picture opens it", bool((s.snapshot("home.photos") or {}).get("viewer")), "")
    # Family member: no Everyone's files. Pictures-only (cara): photos_mode only, My files first.
    with Session(br, base=base, theme="dark") as s:
        s.sign_in("bob"); s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        if w < 760: s.click_text("photos:menu"); time.sleep(2)
        lb = (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("labels")
        rec("1 family member: My files first, no Everyone's files", bool(lb) and lb[0] == "My files" and "Everyone's files" not in lb, str(lb))
    with Session(br, base=base, theme="dark") as s:
        s.sign_in("cara", "carapassword")
        api(s, "POST", "api/folders?path=cara&name=Pictures")
        api(s, "PUT", "api/library-roots", {"my_files": None, "photos": {"folder": "cara/Pictures"}})
        mode = (api(s, "GET", "api/library-roots") or {}).get("photos_mode")
        rec("11 Pictures-only account becomes only these folders", mode == "only", str(mode))
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        if w < 760: s.click_text("photos:menu"); time.sleep(2)
        lb = (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("labels")
        rec("11 Pictures-only: My files first, Pictures listed", bool(lb) and lb[0] == "My files" and "Pictures" in lb, str(lb))
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170p
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170p")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c170p-menu", pyname="p.py", shots_to=d))
