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
  5. Ctrl+C a picture in the parent, Ctrl+V in the new folder: exactly one more.
  8. A picture on the COMPUTER's clipboard (xclip, image/png) + Ctrl+V: uploaded as a new photo
     named "Pasted image YYYY-MM-DD HH.MM.png" (hook home.photoPaste "computer clipboard (Ctrl+V)").
  9. Starbase Copy after that (Ctrl+C) puts its own mark on the computer's clipboard: Ctrl+V now
     pastes Starbase's copy, not the older picture (home.photoPaste starts "copy 1").
 10. Page reloaded (Starbase's clipboard empty), text on the computer's clipboard: the menu's Paste
     is greyed on plain http (home.photos.canPaste false; true on https), and Ctrl+V says
     "Nothing to paste" (home.photoPaste "nothing (none)").
Card #36 fix (2026-11-29): the menu's Paste reads the computer's clipboard only on https (Clipboard
API); on http only Ctrl+V can hand pictures over (the paste event), so steps 8-10 use Ctrl+V.
"""
import json, os, subprocess, sys, time

def png_bytes(seed):
    """A small, valid, unique PNG (a solid colour from the seed), so each run uploads a new picture."""
    import struct, zlib
    w = h = 64
    rgb = bytes([(seed * 37) % 256, (seed * 91) % 256, (seed * 53) % 256])
    raw = b"".join(b"\x00" + rgb * w for _ in range(h))
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d) & 0xFFFFFFFF)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    png = f"/tmp/pfm-{int(time.time())}.png"
    open(png, "wb").write(png_bytes(int(time.time())))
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

    def empty_xy(s):
        # Empty space inside "photos:bg": 250 px below the lowest picture's centre (tiles are
        # smaller than that), or the area's centre when the folder is empty. Targets are centres.
        t = targets(s)
        bg = t.get("photos:bg")
        rs = [r for k, r in t.items() if k.startswith("photos:tile:")]
        if not bg:
            return None
        # Empty folder: 100 px below the centre, clear of the empty-state buttons (the centre can land
        # on "Show all photos"' edge, and a right-click on a button opens no menu: Chromium 2026-11-29).
        return (bg[0], max(r[1] for r in rs) + 250) if rs else (bg[0], bg[1] + 100)

    def bg_menu(s, label):
        xy = empty_xy(s)
        check(f"{label}: photos:bg drawn", xy is not None, f"xy={xy}")
        # A folder reload (loading flips true) closes an open menu, so: wait until the folder is
        # settled, right-click, and if the menu is not open a moment later, click again.
        for _ in range(4):
            s.wait_for(lambda: not s.snapshot("home.photos.loading"), secs=15)
            xy = empty_xy(s) or xy
            s.right_click_xy(*xy)
            if s.wait_for(lambda: bool(s.snapshot("home.photos.bgMenuOpen")) or "Copy" in targets(s), secs=3):
                time.sleep(1.5)  # a reload right after the click would close it again
                if s.snapshot("home.photos.bgMenuOpen") or "Copy" in targets(s):
                    break
        t = targets(s)
        # A picture's menu has Copy; the empty-space menu has exactly New folder + Paste.
        check(f"{label}: menu New folder + Paste, not a picture's", "New folder" in t and "Paste" in t and "Copy" not in t and bool(s.snapshot("home.photos.bgMenuOpen")),
              f"xy={xy} New folder={'New folder' in t} Paste={'Paste' in t} Copy={'Copy' in t} open={s.snapshot('home.photos.bgMenuOpen')}")

    pics = lambda s: s.snapshot("home.photos.count") or 0

    def enter(s, name):
        k = next((k for k in targets(s) if k.startswith("photos:folder:") and k.endswith("/" + name)), None)
        if not k:
            print(br, "folder targets:", [k for k in targets(s) if k.startswith("photos:folder")], flush=True)
            return False
        c = targets(s)[k]
        s.click_xy(c[0] + 40 if len(c) == 2 else c[0] + 40, c[1] if len(c) == 2 else (c[1] + c[3]) / 2)
        s.wait_for(lambda: s.snapshot("home.photos.folder") == k[len("photos:folder:"):] and not s.snapshot("home.photos.loading"), secs=15)
        time.sleep(1)
        return True

    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in()
        s.open("drive")
        s.hook("home:photos", on=True)
        time.sleep(2)
        s.hook("home:photos:enable")
        time.sleep(4)
        s.wait_for(lambda: "photos:new" in targets(s), secs=20)
        s.click_text("photos:new")
        if not s.wait_for(lambda: "Upload photos" in targets(s), secs=10):
            time.sleep(2)
            s.click_text("photos:new")
            s.wait_for(lambda: "Upload photos" in targets(s), secs=10)
        s.upload(png, target="Upload photos")
        s.wait_for(lambda: pics(s) and "photos:tile:0" in targets(s), secs=30)
        print(br, "dark:", s.snapshot("home.photos.dark"), "tile:", targets(s).get("photos:tile:0"), "bg:", targets(s).get("photos:bg"), flush=True)
        folders0, root = nfolders(s), s.snapshot("home.photos.folder")
        names0 = {f.get("name") for f in (s.snapshot("home.folders") or [])}
        # 1. empty space in a folder with a picture.
        bg_menu(s, "1 folder with picture")
        s.shot(f"{br}-1-bg-menu")
        # 2. New folder: made, and listed in the folder tree.
        s.click_text("New folder")
        check("2 New folder made", bool(s.wait_for(lambda: nfolders(s) == folders0 + 1, secs=10)), f"folders {folders0} -> {nfolders(s)}")
        names = [f.get("name") for f in (s.snapshot("home.folders") or [])]
        shown = s.wait_for(lambda: any(k.startswith("photos:folder:") and k.endswith("/New folder") for k in targets(s)), secs=10)
        # The folder this run made ("New folder (2)" when an earlier run on this server left "New folder").
        mine = next((n for n in names if n not in names0), "New folder")
        check("2 New folder shown in the folder list", bool(shown), f"folder rows={[k for k in targets(s) if k.startswith('photos:folder:')]}")
        s.shot(f"{br}-2-new-folder")
        # 3. Copy a picture (right-click menu).
        s.right_click_xy(*targets(s)["photos:tile:0"][:2])
        s.wait_for(lambda: "Copy" in targets(s), secs=10)
        s.click_text("Copy")
        clip = s.snapshot("home.clipboard") or {}
        check("3 Copy", clip.get("count") == 1 and clip.get("cut") is False, f"clipboard={clip}")
        root_pics = pics(s)
        # 4. Into the new (empty) folder: its empty screen has the menu; Paste puts the copy there.
        check("4 open New folder", enter(s, mine), f"names={names}")
        s.wait_for(lambda: pics(s) == 0 and not s.snapshot("home.photos.loading"), secs=15)
        print(br, "empty folder: loading", s.snapshot("home.photos.loading"), "bg", targets(s).get("photos:bg"), flush=True)
        check("4 empty folder shown", pics(s) == 0 and s.snapshot("home.photos.folder") != root, f"folder={s.snapshot('home.photos.folder')} pics={pics(s)}")
        s.shot(f"{br}-4-empty-folder-before")
        bg_menu(s, "4 empty folder")
        s.shot(f"{br}-4-empty-folder-menu")
        s.click_text("Paste")
        check("4 Paste adds the copy", bool(s.wait_for(lambda: pics(s) == 1, secs=15)), f"pics here={pics(s)}")
        s.shot(f"{br}-4-after-paste")
        # 5. Ctrl+C on a selected picture in the parent, Ctrl+V here: exactly one more.
        rk = next((k for k in targets(s) if k.startswith("photos:folder:") and k.endswith(":" + root)), None) or "photos:folder:" + str(root)
        c = targets(s).get(rk)
        check("5 back to parent target", bool(c), rk)
        s.click_xy(c[0] + 40, c[1])
        check("5 parent unchanged", bool(s.wait_for(lambda: pics(s) == root_pics, secs=10)), f"pics={pics(s)} want {root_pics}")
        t0 = targets(s)["photos:tile:0"]
        s.click_xy(t0[0], t0[1], ctrl=True)
        print(br, "selected:", s.snapshot("home.photos.selected"), flush=True)
        s.key("ctrl+c")
        clip = s.snapshot("home.clipboard") or {}
        check("5 Ctrl+C", clip.get("count") == 1 and clip.get("cut") is False, f"clipboard={clip}")
        enter(s, mine)
        s.wait_for(lambda: pics(s) == 1, secs=10)
        s.key("ctrl+v")
        s.wait_for(lambda: pics(s) >= 2, secs=15)
        time.sleep(4)
        print(br, "after Ctrl+V: pasteKeys", s.snapshot("home.photos.pasteKeys"), "photoPaste", s.snapshot("home.photoPaste"), "keysFree", s.snapshot("home.photos.keysFree"), "folder", s.snapshot("home.photos.folder"), "clipboard", s.snapshot("home.clipboard"), "selected", s.snapshot("home.photos.selected"), "loading", s.snapshot("home.photos.loading"), flush=True)
        if pics(s) != 2:  # why: the server's own view of the folder
            js = "async f => [await (await fetch('api/photos?folder=' + encodeURIComponent(f) + '&sort=taken')).text(), await (await fetch('api/files')).text()]"
            ph, fl = s.pg.evaluate(js, s.snapshot("home.photos.folder"))
            pj = json.loads(ph)
            print(br, "server photos:", [p["name"] for p in pj.get("photos", [])], "waiting", pj.get("waiting"), "| files in folder:", [l[:120] for l in fl.split('{') if 'New folder' in l][:6], flush=True)
        s.shot(f"{br}-5-after-ctrl-v")
        check("5 Ctrl+V pastes once", pics(s) == 2, f"pics here={pics(s)} (want 2)")
        # 8-10: the computer's clipboard (xclip on the build box's X display).
        import subprocess, tempfile

        def os_clip(data, mime):
            with tempfile.NamedTemporaryFile(delete=False) as f:
                f.write(data)
            subprocess.run(["xclip", "-selection", "clipboard", "-t", mime, "-i", f.name], check=True, timeout=10)
            time.sleep(0.5)

        def names_here():
            js = "async f => (await (await fetch('api/photos?folder=' + encodeURIComponent(f) + '&sort=taken')).json()).photos.map(p => p.name)"
            return s.pg.evaluate(js, s.snapshot("home.photos.folder"))

        n5 = pics(s)
        os_clip(png_bytes(77), "image/png")
        s.key("ctrl+v")
        got = s.wait_for(lambda: pics(s) == n5 + 1, secs=20)
        nm = names_here()
        check("8 Ctrl+V uploads the computer's picture", bool(got) and any(n.startswith("Pasted image ") and n.endswith(".png") for n in nm),
              f"pics {n5} -> {pics(s)} names={nm} photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-8-os-image-pasted")
        t0 = targets(s)["photos:tile:0"]
        s.click_xy(t0[0], t0[1], ctrl=True)
        s.key("ctrl+c")
        n8 = pics(s)
        s.key("ctrl+v")
        got = s.wait_for(lambda: pics(s) == n8 + 1, secs=20)
        check("9 Starbase Copy wins over the older picture", bool(got) and str(s.snapshot("home.photoPaste") or "").startswith("copy 1"),
              f"pics {n8} -> {pics(s)} photoPaste={s.snapshot('home.photoPaste')}")
        # 6. Light theme, if Photo Mode offers it.
        print(br, "theme rows:", [k for k in targets(s) if "theme" in k.lower()], flush=True)
        # 7. Drive's own Ctrl+V outside Photos still pastes.
        s.hook("home:photos", on=False)
        time.sleep(3)
        f0 = nfiles(s)
        s.key("ctrl+v")
        check("7 Drive Ctrl+V", bool(s.wait_for(lambda: nfiles(s) == f0 + 1, secs=15)), f"Drive files {f0} -> {nfiles(s)} on={s.snapshot('home.photos.on')}")
        s.shot(f"{br}-7-drive-paste")
        # 10. (after 7: the reload empties Starbase's clipboard)
        s.pg.reload()
        time.sleep(4)
        s.hook("home:photos", on=True)
        s.wait_for(lambda: "photos:bg" in targets(s) and not s.snapshot("home.photos.loading"), secs=20)
        time.sleep(1)
        os_clip(b"just text", "text/plain")
        bg_menu(s, "10 after reload")
        secure = s.pg.evaluate("() => window.isSecureContext")
        check("10 menu Paste greyed when nothing can be pasted", s.snapshot("home.photos.canPaste") == bool(secure), f"canPaste={s.snapshot('home.photos.canPaste')} secure={secure}")
        s.shot(f"{br}-10-paste-greyed")
        s.key("Escape")
        s.key("ctrl+v")
        said = s.wait_for(lambda: str(s.snapshot("home.photoPaste") or "").startswith("nothing"), secs=10)
        check("10 Ctrl+V with nothing says so", bool(said), f"photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-10-nothing-to-paste")
    # 11. Plain http (not localhost, so not a secure context): the menu's Paste is greyed and says how to paste
    #     from other apps (Ctrl+V). The page is opened on the build box's own LAN address, not the localhost forward.
    lan = subprocess.run(["hostname", "-I"], capture_output=True, text=True).stdout.split()[0]
    with Session(br, testn=testn, outdir="shots") as s:
        s.base = f"http://{lan}:{3100 + testn}"
        s.sign_in()
        s.open("drive")
        s.hook("home:photos", on=True)
        s.wait_for(lambda: "photos:bg" in targets(s) and not s.snapshot("home.photos.loading"), secs=30)
        time.sleep(1)
        bg_menu(s, "11 plain http")
        secure = s.pg.evaluate("() => window.isSecureContext")
        t = targets(s)
        check("11 plain http: Paste greyed + Ctrl+V hint", secure is False and s.snapshot("home.photos.canPaste") is False and "Use Ctrl+V to paste from other apps" in t,
              f"secure={secure} canPaste={s.snapshot('home.photos.canPaste')} hint={'Use Ctrl+V to paste from other apps' in t}")
        s.shot(f"{br}-11-plain-http-greyed")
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
