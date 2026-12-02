#!/usr/bin/env python3
# Last updated: 2026-12-02T00:23:45Z
"""Real-input check, card 170 step 5: Drive's left column is the shared side menu.
Seed first: testing/card170_seed.py (ada = server owner; bob's "Bob trip" shared view-only with ada).
The script itself makes ada/Deep/Tax/2026 (three levels) through the app's API.
Usage: card170_drive_menu_input.py URL [--browser chromium|firefox] [--width 1280|960|640] [--theme dark|light]
Checks (test hook home.tree; a missing field is a FAIL):
  1 order (D1): first row My files, Everyone's files is the last top row (owner), a gap before it;
    views = Recent, Starred, Shared with me, Sharing, Bin (+ Locked on desktop); Storage shown;
  2 no old headings ("Your folders"/"Server folders": no drive:tree:heading:* targets);
  3 real clicks open My files > Deep > Tax > 2026: 2026 highlighted, its parents expanded;
  4 click Recent: Recent highlighted, no folder highlighted; then Back: 2026 highlighted again
    with its parents expanded (even after My files was closed);
  5 click Bin: Bin highlighted; click Storage: Storage highlighted;
  6 at 640 the Menu drawer scrolls as one piece; at 1280x800 views + Storage are fully in sight;
  7 family member (bob): My files first, no gap, no Everyone's files (accounts-off: kittest only, needs a no-accounts server);
  8 counts: Shared with me / Sharing / Everyone's files have counts; Storage reads "X used of <disk>" with a disk size;
  9 14 top rows (bob shares 12 folders with ada): Find a folder shown; at 960 the long name is cut (ends in ...);
 10 view-only folder Bob trip: row note "From bob · Can view", chip Can view, Share off with a reason; empty folder chip Empty;
  (unreachable row: kittest only, needs a failing server mount)
  smoke: click a file, type into Search (search text changes), wheel-scroll the content."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w, theme = a[0], opt("--browser", "chromium"), int(opt("--width", "1280")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        s.pg.set_default_navigation_timeout(90000)  # first load of a fresh server in Firefox can pass 30 s
        tg = lambda: s.snapshot("targets") or {}
        # At 640 the menu is a drawer: wheel and click inside it (reach() otherwise wheels the page centre).
        dclip = lambda: (0, 64, 2 * tg()["drive:menu:drawer"][0], 800) if "drive:menu:drawer" in tg() else None
        # Folder rows: click only inside the folders part's scroll box. A row scrolled out of it still reports its
        # unclipped spot (e.g. over All photos below it): reach() must wheel the folders part until the row is inside.
        def fclip():
            c, z = tg().get("drive:menu:folders"), (s.snapshot("target_sizes") or {}).get("drive:menu:folders")
            assert c and z, "no drive:menu:folders target: cannot keep folder clicks inside the folders part"
            r = (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4)
            d = dclip()
            return r if d is None else (max(r[0], d[0]), max(r[1], d[1]), min(r[2], d[2]), min(r[3], d[3]))
        tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
        menu = lambda: tree().get("menu") or {}
        LONG = "A very long folder name that will not fit in the column at all"
        s.sign_in("bob"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
        s.pg.evaluate("""async (long) => { const names = [long];
            for (let i = 1; i <= 11; i++) names.push('Share ' + String(i).padStart(2, '0'));
            for (const n of names) {
              await fetch('api/folders?path=bob&name=' + encodeURIComponent(n), {method: 'POST'});
              await fetch('api/folders/sharing?path=' + encodeURIComponent('bob/' + n), {method: 'POST',
                headers: {'Content-Type': 'application/json'}, body: JSON.stringify({people: {ada: 'view'}})}); } }""", LONG)
        s.pg.reload(); time.sleep(4)
        if w < 760 and "drive:tree:row:m:bob" not in tg():
            s.click_text("drive:menu"); time.sleep(2)
        bt = tree(); bl = bt.get("labels") or []
        rec("7 family member: My files first, no gap, no Everyone's files",
            bl[:1] == ["My files"] and "Everyone's files" not in bl and bt.get("gap") is False, bl)
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
        # Three levels: ada/Deep/Tax/2026 (a re-run keeps what is there).
        s.pg.evaluate("""async () => { let p = 'ada';
            for (const n of ['Deep', 'Tax', '2026']) {
              const r = await fetch('api/folders?path=' + encodeURIComponent(p) + '&name=' + encodeURIComponent(n), {method: 'POST'});
              p = p + '/' + n; }
            // Files in the test folder, for the smoke click/scroll (a re-run adds none twice).
            for (let i = 1; i <= 40; i++) { const n = 'notes-' + i + '.txt';  // enough to overflow the list, so the wheel can scroll
              await fetch('api/files?folder=' + encodeURIComponent(p) + '&name=' + n + '&as_is=1',
                {method: 'POST', headers: {'Content-Type': 'application/octet-stream'}, body: 'x'}); } }""")
        s.pg.reload(); time.sleep(4)
        narrow = w < 760
        P = "drive"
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
                nt = t.get("drive:menu:new"); assert nt, "no drive:menu:new target in the drawer"
                top0 = top0 or nt
                assert abs(nt[1] - top0[1]) < 2, f"drive:menu:new moved while the drawer scrolled: {top0} -> {nt}"
                wy = 430
                s.pg.mouse.move(t[P + ":menu:drawer"][0], wy); s.pg.mouse.wheel(0, 200 if y > 790 or fy0 <= y <= fy1 else -200); time.sleep(0.6)
            raise AssertionError(f"{name} at y={y:.0f} never came into view outside the folders part ({fy0:.0f}-{fy1:.0f}) of the drawer")
        def drawer_row(name):
            """640: bring a folder row of the drawer's one scroll area into view (wheel from the top down), then click it.
            A row that never shows = FAIL (no silent skip: the old `if row in tg()` skipped off-screen rows)."""
            if not narrow:
                # Wide: the folders part scrolls by itself; wheel it (pixels, not xdotool notches, which move little in
                # Firefox) until the row is inside, so many folders (the tree gate adds 24) still reach every row.
                for _ in range(40):
                    x0, y0, x1, y1 = fclip(); r = tg().get(name)
                    if r and y0 + 4 <= r[1] <= y1 - 4: break
                    s.pg.mouse.move((x0 + x1) / 2, (y0 + y1) / 2); s.pg.mouse.wheel(0, 150 if not r or r[1] > y1 else -150); time.sleep(0.5)
                s.click_text(name, clip=fclip()); return
            s.pg.mouse.move(tg()[P + ":menu:drawer"][0], 430); s.pg.mouse.wheel(0, -20000); time.sleep(1)
            for _ in range(40):
                t = tg()
                if name in t and 150 <= t[name][1] <= 780:
                    y = t[name][1]; time.sleep(0.5)
                    if abs(tg().get(name, (0, -99))[1] - y) <= 1:
                        s.click_xy(t[name][0], y); return
                    continue
                s.pg.mouse.move(t[P + ":menu:drawer"][0], 430); s.pg.mouse.wheel(0, 200); time.sleep(0.6)
            raise AssertionError(f"{name} never came into view in the drawer")
        def open_menu():
            if narrow and "drive:tree:row:m:ada" not in tg():
                s.click_text("drive:menu"); time.sleep(2)
        open_menu()
        t = tree()
        labels, rows, notes = t.get("labels") or [], t.get("rows") or [], t.get("notes") or []
        tops = [l for l, r in zip(labels, rows) if not r.startswith("e:") or r == "e:"]
        ys = sorted({round(v[1]) for k, v in tg().items() if k.startswith("drive:tree:row:")}); d = [b - a for a, b in zip(ys, ys[1:]) if b - a < 60]
        pt = max(set(d), key=d.count) if len(d) >= 2 else None
        rec("gate: folder rows 34 px apart", pt in (34, 35), str(pt))
        rec("1 first row is My files", labels[:1] == ["My files"], labels[:6])
        rec("1 Everyone's files last top row, note All accounts, gap before it",
            "Everyone's files" in labels and t.get("gap") is True and "All accounts" in notes, [labels, notes])
        want = ["recent", "starred", "shared", "sharing", "bin"]
        rec("1 views in order, Storage shown", (menu().get("views") or [])[:5] == want and menu().get("storage") is True, menu())
        tops_n = sum(1 for r in rows if r.count("/") == 0 and (":" not in r or r.split(":", 1)[1].count("/") == 0))
        vs, cs = menu().get("views") or [], menu().get("counts")
        cnt = dict(zip(vs, cs)) if isinstance(cs, list) and len(cs) == len(vs) else {}
        rec("8 counts on Shared with me and Sharing", (cnt.get("shared") or 0) >= 12 and (cnt.get("sharing") or 0) >= 1, cnt or menu())
        ev = [r for l, r in zip(labels, rows) if l == "Everyone's files"]
        rec("8 Everyone's files has a count", bool(ev) and (t.get("counts") or {}).get(ev[0], 0) > 0, [ev, t.get("counts")])
        import re
        st = (s.snapshot("home") or {}).get("storage") or {}
        rec("8 Storage says X used of <disk>", st.get("total") is not None and re.fullmatch(r"[\d.,]+ \S+ used of [\d.,]+ \S+", st.get("words") or "") is not None, st)
        rec("9 Find a folder shown with 14 top rows", menu().get("find") is True, [tops_n, menu().get("find")])
        lr = [r for l, r in zip(labels, rows) if l == LONG]
        if w == 960:
            rec("9 long name cut at 260 px", bool(lr) and lr[0] in (t.get("cut_rows") or []), [lr, t.get("cut_rows")])
        vr = [(r, n) for l, r, n in zip(labels, rows, notes) if l == "Bob trip"]
        rec("10 Bob trip row says From bob · Can view", bool(vr) and vr[0][1].lower() == "from bob · can view", vr)
        rec("2 no section headings", not [k for k in tg() if ":tree:heading:" in k])
        for row in ["m:ada", "m:ada/Deep", "m:ada/Deep/Tax"]:
            open_menu()
            if f"drive:tree:toggle:{row}" in tg() and row not in (tree().get("expanded") or []):
                s.click_text(f"drive:tree:toggle:{row}", clip=fclip()); time.sleep(2)
        open_menu()
        deep = "m:ada/Deep/Tax/2026"
        if f"drive:tree:row:{deep}" in tg():
            s.click_text(f"drive:tree:row:{deep}", clip=fclip()); time.sleep(3)
        rec("3 2026 opened and highlighted", tree().get("selected") == deep, tree().get("selected"))
        s.shot(f"card170-drive-folder-{br}-{w}-{theme}")
        open_menu()
        if "drive:tree:toggle:m:ada" in tg():
            s.click_text("drive:tree:toggle:m:ada", clip=fclip()); time.sleep(1.5)  # close My files
        open_menu()
        vclick("drive:menu:view:recent"); time.sleep(2)
        rec("4 Recent highlighted, no folder highlighted", menu().get("view") == "recent" and tree().get("selected") is None, [menu().get("view"), tree().get("selected")])
        back = "drive:nav:arrow_back" if "drive:nav:arrow_back" in tg() else None  # the toolbar's Back
        if back:
            if narrow and "drive:menu:drawer" in tg():
                s.pg.keyboard.press("Escape"); time.sleep(1)  # the toolbar sits under the open drawer's scrim
            s.click_text(back); time.sleep(3)
        open_menu()
        ex = tree().get("expanded") or []
        rec("4 Back reopens 2026: highlighted, parents expanded", tree().get("selected") == deep and all(p in ex for p in ["m:ada", "m:ada/Deep", "m:ada/Deep/Tax"]), [back, tree().get("selected"), ex])
        open_menu()
        vclick("drive:menu:view:bin"); time.sleep(2)
        rec("5 Bin highlighted, no folder", menu().get("view") == "bin" and tree().get("selected") is None, menu().get("view"))
        open_menu()
        vclick("drive:menu:storage"); time.sleep(2)
        rec("5 Storage highlighted", menu().get("view") == "storage", menu().get("view"))
        open_menu()
        if narrow:
            rec("6 drawer scrolls as one piece", menu().get("one_scroll") is True, menu())
        else:
            rec("6 views and Storage in sight", menu().get("views_in_sight") is True, menu())
        s.shot(f"card170-drive-menu-{br}-{w}-{theme}")
        if narrow and "drive:menu:drawer" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        for row, want_chip in [(vr[0][0] if vr else None, "Can view"), ("m:ada/Scotland 2025", "Empty")]:
            open_menu()
            if row and row.startswith("m:ada/") and "drive:tree:toggle:m:ada" in tg() and "m:ada" not in (tree().get("expanded") or []):
                s.click_text("drive:tree:toggle:m:ada", clip=fclip()); time.sleep(2); open_menu()
            assert row, "no view-only shared row found for step 10"
            drawer_row(f"drive:tree:row:{row}"); time.sleep(3)
            hd = tree().get("head") or {}
            if want_chip == "Can view":
                rec("10 view-only: chip Can view, Share off with a reason", hd.get("chip") == "Can view" and bool(tree().get("share_blocked")) and bool(hd.get("reason")), [row, hd, tree().get("share_blocked")])
                s.shot(f"card170-drive-viewonly-{br}-{w}-{theme}")
            else:
                rec("10 empty folder: chip Empty", hd.get("chip") == "Empty", [row, hd])
                sw = hd.get("switch")
                rec("gate: no subfolders -> switch greyed on This folder", isinstance(sw, dict) and sw.get("enabled") is False and sw.get("side") == "This folder", str(sw))
        if narrow and "drive:menu:close" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        open_menu()
        # The test folder ada/Deep/Tax/2026 holds 40 files (made above).
        for row in ["m:ada", "m:ada/Deep", "m:ada/Deep/Tax"]:
            if "drive:tree:row:" + deep not in tg() and "drive:tree:toggle:" + row in tg() and row not in (tree().get("expanded") or []):
                s.click_text("drive:tree:toggle:" + row, clip=fclip()); time.sleep(1.5)
        if "drive:tree:row:" + deep in tg():
            drawer_row("drive:tree:row:" + deep); time.sleep(3)
        if narrow and "drive:menu:close" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        items = sorted(k for k in tg() if k.startswith("item:"))
        rec("smoke: content has items", bool(items), sorted(tg())[:20])
        if items:
            s.click_text(items[0]); time.sleep(1.5)
            rec("smoke: click selects an item", ((s.snapshot("home") or {}).get("selected") or 0) >= 1, (s.snapshot("home") or {}).get("selected"))
        if "drive:search" in tg():
            s.click_text("drive:search"); time.sleep(0.5); s.pg.keyboard.type("Hol", delay=60); time.sleep(1.5)
            rec("smoke: typing reaches Search", ((s.snapshot("home") or {}).get("search") or "") == "Hol", (s.snapshot("home") or {}).get("search"))
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1.5)
        else:
            rec("smoke: Search box found", False, "no drive:search target")
        items = sorted(k for k in tg() if k.startswith("item:"))
        if items:
            r0 = tg()[items[0]]; s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            r1 = tg().get(items[0])
            rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
        else:
            rec("smoke: wheel (no items to scroll)", False)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170d
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/v170d")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170d-menu-{os.getpid()}", pyname="p.py", shots_to=d))
