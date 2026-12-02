#!/usr/bin/env python3
# Last updated: 2026-12-02T05:13:30Z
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


def png():
    """A small PNG with a colour unique to this run (Photos skips identical bytes)."""
    import struct, zlib
    c = int(time.time() * 1000) & 0xFFFFFF
    row = b"\x00" + bytes([c >> 16, (c >> 8) & 255, c & 255]) * 64
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 64, 48, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(row * 48)) + chunk(b"IEND", b"")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w = a[0], opt("--browser", "chromium"), int(opt("--width", "1280"))
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        # At 640 the menu is a drawer: wheel and click inside it (reach() otherwise wheels the page centre).
        dclip = lambda: (0, 64, 2 * tg()["photos:menu:drawer"][0], 800) if "photos:menu:drawer" in tg() else None
        # Folder rows: click only inside the folders part's scroll box. A row scrolled out of it still reports its
        # unclipped spot (e.g. over All photos below it): reach() must wheel the folders part until the row is inside.
        def fclip():
            c, z = tg().get("photos:menu:folders"), (s.snapshot("target_sizes") or {}).get("photos:menu:folders")
            assert c and z, "no photos:menu:folders target: cannot keep folder clicks inside the folders part"
            r = (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4)
            d = dclip()
            return r if d is None else (max(r[0], d[0]), max(r[1], d[1]), min(r[2], d[2]), min(r[3], d[3]))
        tree = lambda: ((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}
        menu = lambda: tree().get("menu") or {}
        s.sign_in("ada")
        cara = f"cara{int(time.time())}"  # a new account per run: the old-setup migration only applies before any save
        api(s, "POST", "api/users", {"username": cara, "name": "Cara", "password": "carapassword"})
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        narrow = w < 760
        P = "photos"
        def open_menu():
            if narrow and "photos:menu:drawer" not in tg():
                s.click_text("photos:menu"); time.sleep(2)
        def drawer_row(name):
            """640: wheel the drawer's one scroll area from the top until the row is in view, then click it (FAIL if never)."""
            open_menu(); s.pg.mouse.move(tg()[P + ":menu:drawer"][0], 430); s.pg.mouse.wheel(0, -20000); time.sleep(1)
            for _ in range(40):
                t = tg()
                if name in t and 150 <= t[name][1] <= 780:
                    y = t[name][1]; time.sleep(0.5)
                    if abs(tg().get(name, (0, -99))[1] - y) <= 1:
                        s.click_xy(t[name][0], y); return
                    continue
                s.pg.mouse.move(t[P + ":menu:drawer"][0], 430); s.pg.mouse.wheel(0, 200); time.sleep(0.6)
            raise AssertionError(f"{name} never came into view in the drawer")
        def vclick(name):
            """Click a view/Storage row. In the 640 drawer the folders part is its own scroll box: wheel the drawer at a
            spot OUTSIDE it (reach() wheels the clip centre, which sits over the folders, so the views never came into
            view, and a click could land on a folder row instead). A view row under the folders part = FAIL."""
            if not narrow:
                s.click_text(name, clip=dclip()); return
            top0 = None
            for _ in range(15):
                t, z = tg(), s.snapshot("target_sizes") or {}
                assert name in t and P + ":menu:drawer" in t, f"no {name} / drawer target"
                x, y = t[name]; c, fz = t.get(P + ":menu:folders"), z.get(P + ":menu:folders")
                fy0, fy1 = (c[1] - fz[1] / 2, c[1] + fz[1] / 2) if c and fz else (0, 0)
                if 70 <= y <= 790 and not (fy0 <= y <= fy1):
                    time.sleep(0.5)  # the wheel scroll animates: click only once the row has stopped moving
                    if abs(tg().get(name, (0, -99))[1] - y) > 1:
                        continue
                    s.click_xy(x, y); time.sleep(1.5)
                    open_menu()  # the drawer closes on a click and the menu/tree snapshot is only fresh while it is drawn
                    return
                # Since c170q the folders, views and Storage share ONE scroll area under the pinned top button: wheel the
                # middle of the drawer (a wheel at y=70 hit the pinned slot). The top button must never move.
                nt = t.get("photos:menu:upload"); assert nt, "no photos:menu:upload target in the drawer"
                top0 = top0 or nt
                assert abs(nt[1] - top0[1]) < 2, f"photos:menu:upload moved while the drawer scrolled: {top0} -> {nt}"
                wy = 430
                s.pg.mouse.move(t[P + ":menu:drawer"][0], wy); s.pg.mouse.wheel(0, 200 if y > 790 or fy0 <= y <= fy1 else -200); time.sleep(0.6)
            raise AssertionError(f"{name} at y={y:.0f} never came into view outside the folders part ({fy0:.0f}-{fy1:.0f}) of the drawer")
        if narrow:
            s.click_text("photos:menu"); time.sleep(2)
            rec("drawer scrolls as one", menu().get("one_scroll") is True, str(menu()))
            s.shot(f"{br}-{w}-drawer")
        def pitch(prefix):
            """Row pitch of the folder rows (mockup gate: 34 px). Fewer than 3 rows = FAIL (no silent pass)."""
            ys = sorted({round(v[1]) for k, v in tg().items() if k.startswith(prefix)})
            d = [b - a for a, b in zip(ys, ys[1:]) if b - a < 60]
            return max(set(d), key=d.count) if len(d) >= 2 else None
        rec("gate: folder rows 34 px apart", pitch("photos:tree:row:") in (34, 35), str(pitch("photos:tree:row:")))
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
                s.click_text(f"photos:tree:toggle:{path}", clip=fclip()); time.sleep(1.5)
            path = f"{path}/{seg}"
        s.click_text(f"photos:tree:toggle:{path}", clip=fclip()); time.sleep(1.5)
        deep = f"{path}/Cornwall"
        s.click_text(f"photos:tree:row:{deep}", clip=fclip()); time.sleep(3)
        rec("2 deep folder highlighted", tree().get("selected") == deep, str(tree().get("selected")))
        hs = ((s.snapshot("home.photos") or {}).get("head") or {}).get("switch")
        rec("gate: no subfolders -> switch greyed on This folder", isinstance(hs, dict) and hs.get("enabled") is False and hs.get("side") == "This folder", str(hs))
        rec("2 no view highlighted", menu().get("view") is None, str(menu().get("view")))
        s.shot(f"{br}-{w}-deep")
        open_menu()
        vclick("photos:menu:view:all"); time.sleep(2)
        rec("3 All photos highlighted", menu().get("view") == "all" and tree().get("selected") is None, str(menu()))
        # Read the head on All photos itself: the Albums tab draws no folder head (head is null there).
        ha = (s.snapshot("home.photos") or {}).get("head") or {}
        rec("gate: All photos has no folder switch", ha.get("title") == "All photos" and ha.get("switch") is None, str(ha))
        s.shot(f"{br}-{w}-all")
        vclick("photos:menu:view:albums"); time.sleep(2)
        rec("3 Albums highlighted", menu().get("view") == "albums")
        head = lambda: (s.snapshot("home.photos") or {}).get("head") or {}
        def open_row(rid):
            if narrow:
                drawer_row(f"photos:tree:row:{rid}"); time.sleep(3); return True
            if f"photos:tree:row:{rid}" not in tg():
                return False
            s.reach(f"photos:tree:row:{rid}", fclip()); time.sleep(1.5)  # let the wheel's smooth scroll settle
            s.click_text(f"photos:tree:row:{rid}", clip=fclip()); time.sleep(3); return True
        shared = next((r for r, n in zip(tree().get("rows") or [], tree().get("notes") or []) if "bob" in n.lower() and "can view" in n.lower()), None)
        rec("8 open bob's folder", shared is not None and open_row(shared), str(shared))
        h = head(); s.shot(f"{br}-{w}-viewonly")
        rec("8 view-only: Can view chip, note names bob, Share greyed with reason", h.get("chip") == "Can view" and "bob" in (h.get("note") or "").lower() and bool(h.get("reason")), str(h))
        # Photos lists only folders holding pictures (A6): the seed's empty "Scotland 2025" is a Drive-only check.
        # (Before 2026-12-02 this clicked a row that is never there and read the previous row's header: false FAIL.)
        rec("empty folder not listed in Photos (A6)", "photos:tree:row:ada/Scotland 2025" not in tg() and "ada/Scotland 2025" not in (tree().get("rows") or []), "")
        rec("count line has both counts", open_row("ada/Holidays") and "with subfolders" in (head().get("count") or "") and "in this folder" in (head().get("count") or ""), str(head()))
        rec("links: My files row opens My files with its count line", open_row("ada") and tree().get("selected") == "ada" and head().get("title") == "My files" and "with subfolders" in (head().get("count") or ""), str([tree().get("selected"), head()]))
        s.shot(f"{br}-{w}-myfiles")
        # Smoke runs in Holidays: the seed turns photos on there (under "all of My files" My files shows its pictures too, card 170).
        rec("smoke: Holidays opened for the smoke checks", open_row("ada/Holidays") and tree().get("selected") == "ada/Holidays", str(tree().get("selected")))
        if narrow and "photos:menu:drawer" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        # smoke: click the content, type in the search box, wheel-scroll.
        tiles = [k for k in tg() if k.startswith("photos:tile:")]
        rec("smoke: tiles to click", bool(tiles), str([len(tiles), head(), sorted(k for k in tg() if k.startswith("photos:"))[-12:]]))
        vis = lambda: sorted((k, tuple(v) if isinstance(v, list) else str(v)) for k, v in tg().items() if k.startswith("photos:tile:"))
        before = vis() or None  # tile targets and their rects: a scroll moves them
        s.pg.mouse.move(w * 0.7, 500); s.pg.mouse.wheel(0, 900); time.sleep(1.5)
        after = vis() or None
        rec("smoke: wheel scrolled the content", before is not None and after is not None and after != before, f"{len(before or [])} tiles before")
        tiles = sorted(k for k in tg() if k.startswith("photos:tile:"))  # after the wheel: the old tiles scrolled away
        rec("smoke: tiles in sight after the wheel", bool(tiles), "")
        if tiles:
            s.click_text(tiles[0]); time.sleep(2)
            rec("smoke: clicking a picture opens it", bool((s.snapshot("home.photos") or {}).get("viewer")), str(tiles[0]))
        s.pg.keyboard.press("Escape"); time.sleep(1.5)  # close the viewer
        r0 = s.snapshot("home.photos") or {}
        s.click_text("workspace:search"); s.pg.keyboard.type("zz"); time.sleep(2)
        rec("smoke: typed into search", (s.snapshot("home.photos") or {}).get("query") == "zz", str((s.snapshot("home.photos") or {}).get("query")))
        s.pg.keyboard.press("Escape"); s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
    # Family member: no Everyone's files. Pictures-only (cara): photos_mode only, My files first.
    with Session(br, base=base, theme="dark") as s:
        s.sign_in("bob"); s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        if w < 760: s.click_text("photos:menu"); time.sleep(2)
        lb = (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("labels")
        rec("1 family member: My files first, no Everyone's files", bool(lb) and lb[0] == "My files" and "Everyone's files" not in lb, str(lb))
    with Session(br, base=base, theme="dark") as s:
        s.sign_in(cara, "carapassword")
        tg2 = lambda: s.snapshot("targets") or {}
        api(s, "POST", f"api/folders?path={cara}&name=Pictures")
        api(s, "PUT", "api/library-roots", {"my_files": None, "photos": {"folder": "Pictures"}})  # relative to My files
        # A folder under My files shows in the Photos tree only once it holds pictures (spec A6): put one in Pictures.
        r = s.ctx.request.fetch(s.base.rstrip("/") + "/" + f"api/files?folder={cara}/Pictures&name=one.png&as_is=1",
                                method="POST", data=png(), headers={"content-type": "application/octet-stream"})
        rec("11 picture uploaded into Pictures", r.ok, str(r.status))
        mode = (api(s, "GET", "api/library-paths") or {}).get("photos_mode")
        rec("11 Pictures-only account becomes only these folders", mode == "only", str(mode))
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
        if w < 760: s.click_text("photos:menu"); time.sleep(2)
        for _ in range(12):  # the scan counts the new picture a little later
            lb = (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("labels") or []
            # Nothing is open on All photos, so My files starts closed (mockup: only the open folder is opened down
            # to): open it with its arrow, then Pictures must be its row.
            if f"photos:tree:toggle:{cara}" in tg2() and cara not in ((((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("expanded") or []):
                s.click_text(f"photos:tree:toggle:{cara}"); time.sleep(1.5)
                lb = (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("labels") or []
            if "Pictures" in lb: break
            s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(4)
            if w < 760: s.click_text("photos:menu"); time.sleep(2)
        rec("11 Pictures-only: My files first, Pictures listed", bool(lb) and lb[0] == "My files" and "Pictures" in lb,
            str([lb, (((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}).get("expanded"),
                 ((s.snapshot("home.photos") or {}).get("tree") or {}).get("counted"), [k for k in tg2() if "tree:" in k]]))
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170p
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170p")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170p-menu-{os.getpid()}", pyname="p.py", shots_to=d))
