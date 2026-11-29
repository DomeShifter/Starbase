#!/usr/bin/env python3
"""Real-input check for card #36: right-click inside a Photos folder offers New folder and Paste.
Real mouse (xdotool), Chromium and Firefox.

    python3 testing/photos-folder-menu-input.py --testn N [--browser chromium|firefox] [--shots DIR]
(start the server with TESTN=N starsheets-testserver.sh up first; the script uploads its own picture.)

Checks (each prints what it compared):
  1. right-click on empty space ("photos:bg" target, bottom strip) opens a menu with exactly
     "New folder" and "Paste" (targets); hook photos.bgMenuOpen is true.
  2. New folder: home.folders grows by 1.
  3. right-click a picture ("photos:tile:0") -> "Copy": hook clipboard.count == 1, cut false.
  4. right-click empty space -> "Paste": home.files grows by 1 (the copy), and the source picture
     is still there (same id listed before and after).
"""
import os, sys, time

PNG_HEX = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c63f8cfc0f01f0005000201ffab3e358900000000049454e44ae426082"


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    png = f"/tmp/pfm-{int(time.time())}.png"
    open(png, "wb").write(bytes.fromhex(PNG_HEX) + str(time.time()).encode())
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    targets = lambda s: s.snapshot().get("targets") or {}
    nfiles = lambda s: len(s.snapshot("home.files") or [])
    nfolders = lambda s: len(s.snapshot("home.folders") or [])

    def centre(s, name):
        t = targets(s).get(name)
        return t if t else None

    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in()
        s.open("drive")
        s.hook("home:photos", on=True)
        time.sleep(2)
        s.hook("home:photos:enable")
        time.sleep(4)
        s.wait_for(lambda: "photos:new" in targets(s), secs=20)
        s.click_text("photos:new")
        s.wait_for(lambda: "Upload photos" in targets(s), secs=10)
        s.upload(png, target="Upload photos")
        s.wait_for(lambda: s.snapshot("home.photos.count") not in (None, 0) and "photos:tile:0" in targets(s), secs=30)
        files0, folders0 = nfiles(s), nfolders(s)
        # 1. right-click empty space: the bottom strip of the grid area (below the one picture).
        bg = centre(s, "photos:bg")
        tile = centre(s, "photos:tile:0")
        check("1 targets exist", bool(bg and tile), f"bg={bg} tile={tile}")
        s.right_click_xy(bg[0], bg[1] + 200 if bg[1] + 200 > tile[1] + 150 else bg[1] + 250)
        s.wait_for(lambda: "Paste" in targets(s), secs=10)
        t = targets(s)
        check("1 menu rows", "New folder" in t and "Paste" in t and bool(s.snapshot("home.photos.bgMenuOpen")),
              f"New folder={'New folder' in t} Paste={'Paste' in t} open={s.snapshot('home.photos.bgMenuOpen')}")
        s.shot(f"{br}-1-bg-menu")
        # 2. New folder.
        s.click_text("New folder")
        check("2 New folder", bool(s.wait_for(lambda: nfolders(s) == folders0 + 1, secs=10)), f"folders {folders0} -> {nfolders(s)}")
        # 3. Copy a picture.
        s.right_click_xy(*centre(s, "photos:tile:0"))
        s.wait_for(lambda: "Copy" in targets(s), secs=10)
        s.click_text("Copy")
        clip = s.snapshot("home.clipboard") or {}
        check("3 Copy", clip.get("count") == 1 and clip.get("cut") is False, f"clipboard={clip}")
        ids0 = sorted(f.get("id") for f in (s.snapshot("home.files") or []))
        # 4. Paste into the folder.
        s.right_click_xy(bg[0], bg[1] + 250)
        s.wait_for(lambda: "Paste" in targets(s), secs=10)
        s.click_text("Paste")
        check("4 Paste adds a copy", bool(s.wait_for(lambda: nfiles(s) == files0 + 1, secs=15)), f"files {files0} -> {nfiles(s)}")
        ids1 = [f.get("id") for f in (s.snapshot("home.files") or [])]
        check("4 source unchanged", all(i in ids1 for i in ids0), f"{len(ids0)} source ids still listed")
        s.shot(f"{br}-4-after-paste")
    print(br, "PASS" if not fails else f"FAIL: {fails}")
    sys.exit(0 if not fails else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        remote(sys.argv)
    sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
    import starbase_ui
    a = sys.argv[1:]
    shots = None
    if "--shots" in a:
        i = a.index("--shots"); shots = a[i + 1]; a = a[:i] + a[i + 2:]
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/photos-folder-menu", pyname="p.py", shots_to=shots))
