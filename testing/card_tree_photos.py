#!/usr/bin/env python3
# Last updated: 2026-11-30T21:00:00Z
"""Real-input check, card tree PR 3: Photos' folder tree, crumbs and This folder / Include subfolders switch.
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set dates
Run: card_tree_photos.py http://<host>:<port> --browser chromium|firefox [--width 640]
Checks (counts compared, never 0): Library shows everything; the tree lists picture folders with counts;
a folder opens on Include subfolders; This folder shrinks or keeps the grid and is remembered after reload;
crumb Library goes back; the ⋮ menu has no Show; smoke: click the grid, type in search, wheel-scroll."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pctree", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/tree3h")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    w = int(a[a.index("--width") + 1]) if "--width" in a else 1280
    p = f"{br}-{w}-tree"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    tree = lambda: (S.snapshot("home.photos") or {}).get("tree") or {}
    count = lambda: (S.snapshot("home.photos") or {}).get("count") or 0
    tg = lambda: S.snapshot("targets") or {}
    lines = lambda: (S.snapshot("home.photos") or {}).get("countLines") or []
    def once(label, n, word="pictures"):
        # The count shows ONCE, short ("7 pictures"), and stays on one line (no wrap marker).
        l = lines(); rec(f"{label}: count line once, short", l == [f"{n} {word if n != 1 else word[:-1]}"], l)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(1.5); S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    if w >= 700: S.click_text("Library"); time.sleep(4)
    else: S.click_text("photos:menu"); time.sleep(2); S.click_text("Library"); time.sleep(4)
    lib = count(); t = tree()
    rec("Library = everything", t.get("libraryView") is True and lib > 0, f"count={lib}")
    rows = (t.get("tree") or {}).get("rows") or []
    rec("tree lists picture folders", len(rows) > 0, f"rows={rows[:6]}")
    rec("crumb Library shown", "photos:crumb:0" in tg())
    S.shot(f"{p}-1-library")
    folder = next((r for r in rows if f"photos:tree:row:{r}" in tg()), None)
    if folder is None: rec("a tree row is clickable", False); print("RESULT FAIL"); sys.exit(1)
    S.click_text(f"photos:tree:row:{folder}"); time.sleep(4)
    t = tree(); sub = count()
    rec("folder opens on Include subfolders", t.get("side") == "Include subfolders" and not t.get("libraryView"), f"side={t.get('side')} count={sub}")
    rec("folder narrows the grid", 0 < sub <= lib, f"{sub} of {lib}")
    once("folder with subfolders", sub); S.shot(f"{p}-2-folder-sub")
    if "photos:menu:close" in tg(): S.click_text("photos:menu:close"); time.sleep(1.5)
    S.click_text("photos:scope:this"); time.sleep(4)
    only = count()
    rec("This folder: grid <= with subfolders", only <= sub and tree().get("side") == "This folder", f"{only} <= {sub}")
    once("this folder", only); S.shot(f"{p}-3-this-folder")
    # Server folders: expand Media, open Holiday (7 with subfolders, 4 alone), the 150-character folder, a shared folder.
    media = "ada/starbase-mounts/Media"
    if w >= 700:
        print("targets", [k[-40:] for k in tg() if "tree" in k][:30], flush=True)
        S.click_text(f"photos:tree:toggle:{media}"); time.sleep(4)
        rows = tree().get("tree", {}).get("rows") or []
        rec("Media expands to its folders", any(r.startswith(media + "/") for r in rows), f"rows={[r[-30:] for r in rows]}")
        hol = f"{media}/Holiday"
        S.click_text(f"photos:tree:row:{hol}"); time.sleep(4)
        # The switch side is remembered: it was left on This folder above, so Holiday opens with 4.
        rec("Holiday opens on the remembered This folder = 4", count() == 4 and tree().get("side") == "This folder", count())
        S.click_text("photos:scope:all"); time.sleep(4)
        S.wait_for(lambda: count() == 7, secs=10); a = count(); rec("Holiday Include subfolders = 7", a == 7 and tree().get("side") == "Include subfolders", a)
        S.click_text("photos:scope:this"); time.sleep(4)
        rec("Holiday This folder = 4", count() == 4, count())
        S.click_text("photos:scope:all"); time.sleep(3)
        once("Holiday with subfolders", 7); S.shot(f"{p}-5-holiday")
        longr = next((r for r in tree().get("tree", {}).get("rows") or [] if "LongName" in r), None)
        rec("150-char folder row exists", longr is not None and len(longr.split("/")[-1]) == 150, longr and len(longr))
        if longr:
            cut = tree().get("tree", {}).get("cut_rows") or []
            rec("150-char row is cut to one line with '…'", longr in cut, cut[:2])
            rec("short rows are not cut", "ada/Trips" not in cut)
            pos = tg().get(f"photos:tree:row:{longr}")
            if pos:
                S.pg.mouse.move(pos[0], pos[1]); time.sleep(1.5); S.shot(f"{p}-6a-long-hover")
            S.click_text(f"photos:tree:row:{longr}"); time.sleep(4)
            rec("150-char folder opens (2 pictures)", count() == 2, count()); S.shot(f"{p}-6-long")
        S.click_text("photos:tree:row:ada/Trips"); time.sleep(4)
        rec("Trips opens (24)", count() == 24, count()); S.shot(f"{p}-7-trips-shared")
    else:
        S.click_text("photos:menu"); time.sleep(2)
        rec("Menu drawer opens with folders", "photos:menu:close" in tg() and any(k.startswith("photos:tree:row:") for k in tg()), list(tg())[:8])
        S.shot(f"{p}-8-drawer")
        S.click_text("photos:tree:row:ada/Trips"); time.sleep(4)
        rec("drawer row opens Trips (24)", count() == 24, count()); S.shot(f"{p}-9-after-drawer")
        if "photos:menu:close" in tg(): S.click_text("photos:menu:close"); time.sleep(1)
        S.click_text("photos:menu"); time.sleep(1.5); S.pg.keyboard.press("Escape"); time.sleep(1)
        rec("Escape closes the drawer", "photos:menu:close" not in tg())
    S.pg.reload(wait_until="load")
    for _ in range(12):
        time.sleep(3)
        try: S.hook("home:photos", on=True); break
        except Exception: pass
    time.sleep(3)
    rec("switch remembered after reload", (tree().get("side") == ("This folder" if w < 700 else "Include subfolders")), f"side={tree().get('side')}")
    S.click_text("photos:crumb:0"); time.sleep(4)
    rec("crumb Library goes back to everything", tree().get("libraryView") is True and count() == lib, f"count={count()}")
    S.click_text("photos:more"); time.sleep(1.5)
    rec("⋮ menu has no Show", "photos:view:show" not in tg() and "photos:view:type" in tg())
    S.pg.keyboard.press("Escape"); time.sleep(1)
    # Smoke: the grid still takes clicks, typing and the wheel.
    S.click_text("photos:crumb:0"); time.sleep(3)
    before = len(S.pg.screenshot()); S.pg.mouse.move(w * 0.6, 500); S.pg.mouse.wheel(0, 1200); time.sleep(1.5)
    rec("smoke: wheel scrolled the grid", len(S.pg.screenshot()) != before)
    S.pg.mouse.wheel(0, -3000); time.sleep(1.5)
    tile = next((k for k in tg() if k.startswith("photos:tile:")), None)
    S.click_text(tile); time.sleep(3)
    rec("smoke: click on a picture opened the viewer", bool(S.snapshot("home.photos.viewer")), str(S.snapshot("home.photos.viewer"))[:60])
    S.pg.keyboard.press("Escape"); time.sleep(1.5)
    n0 = count()
    S.click_text("photo-search"); time.sleep(1); S.pg.keyboard.type("zzqq"); S.pg.keyboard.press("Enter"); time.sleep(3)
    sn = S.snapshot("home.photos") or {}
    rec("smoke: typing in search took effect", count() != n0 or bool(sn.get("chips")) or bool(sn.get("described")), f"{n0} -> {count()} chips={sn.get('chips')}")
    S.shot(f"{p}-4-smoke")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
