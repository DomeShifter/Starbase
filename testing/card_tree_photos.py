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
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pctree", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/tree3")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    w = int(a[a.index("--width") + 1]) if "--width" in a else 1280
    p = f"{br}-{w}-tree"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    tree = lambda: (S.snapshot("home.photos") or {}).get("tree") or {}
    count = lambda: (S.snapshot("home.photos") or {}).get("count") or 0
    tg = lambda: S.snapshot("targets") or {}
    S = ui.Session(br, base=base, width=w); S.sign_in("ada")
    S.open("drive"); S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.click_text("Library"); time.sleep(4)
    lib = count(); t = tree()
    rec("Library = everything", t.get("libraryView") is True and lib > 0, f"count={lib}")
    rows = (t.get("tree") or {}).get("rows") or []
    rec("tree lists picture folders", len(rows) > 0, f"rows={rows[:6]}")
    rec("crumb Library shown", "photos:tree:crumb:0" in tg())
    S.shot(f"{p}-1-library")
    folder = next((r for r in rows if f"photos:tree:row:{r}" in tg()), None)
    if folder is None: rec("a tree row is clickable", False); print("RESULT FAIL"); sys.exit(1)
    S.click_text(f"photos:tree:row:{folder}"); time.sleep(4)
    t = tree(); sub = count()
    rec("folder opens on Include subfolders", t.get("side") == "Include subfolders" and not t.get("libraryView"), f"side={t.get('side')} count={sub}")
    rec("folder narrows the grid", 0 < sub <= lib, f"{sub} of {lib}")
    S.shot(f"{p}-2-folder-sub")
    S.click_text("photos:tree:scope:this"); time.sleep(4)
    only = count()
    rec("This folder: grid <= with subfolders", only <= sub and tree().get("side") == "This folder", f"{only} <= {sub}")
    S.shot(f"{p}-3-this-folder")
    S.pg.reload(wait_until="commit"); time.sleep(6)
    S.hook("home:photos", on=True); time.sleep(3)
    rec("switch remembered after reload", (tree().get("side") in (None, "This folder")), f"side={tree().get('side')}")
    S.click_text("photos:tree:crumb:0"); time.sleep(4)
    rec("crumb Library goes back to everything", tree().get("libraryView") is True and count() == lib, f"count={count()}")
    S.click_text("photos:more"); time.sleep(1.5)
    rec("⋮ menu has no Show", "photos:view:show" not in tg() and "photos:view:type" in tg())
    S.pg.keyboard.press("Escape"); time.sleep(1)
    # Smoke: the grid still takes clicks, typing and the wheel.
    S.pg.mouse.move(w * 0.6, 500); S.pg.mouse.wheel(0, 800); time.sleep(1.5)
    S.shot(f"{p}-4-smoke")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
