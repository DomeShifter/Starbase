"""Real-input check for card #108: a picture on the computer's clipboard pastes into an open
Photos folder, by Ctrl+V and by the folder menu's Paste, in Chromium and Firefox (plain http).

  1. Photos on, one picture uploaded (seed: the Upload photos picker, as photos-folder-menu-input.py).
  2. A PNG on the computer's clipboard (xclip) + Ctrl+V in the grid: home.photos.count + 1, a photo
     named "Pasted image ....png", home.photoPaste "computer clipboard (Ctrl+V)".
  3. Page reloaded (Starbase's own clipboard empty), a new PNG on the clipboard. Right-click empty
     space: the menu's Paste is enabled (not greyed); clicking it shows the shared card
     (home.pastePromptShown true, target "paste prompt"; home.photoPaste "prompt").
  4. Ctrl+V while the card waits: the card closes and the picture is uploaded (count + 1).
  5. The page keeps the keyboard afterwards: Ctrl+A still selects (home.photos.albums.selected non-empty).

Run: python3 testing/photos-paste-input.py --testn N --browser chromium|firefox
"""
import os, struct, subprocess, sys, tempfile, time, zlib


def png_bytes(seed):
    w, h = 24, 16
    rows = []
    for y in range(h):
        rows.append(b"\x00" + b"".join(bytes(((x * 9 + seed) % 256, (y * 13 + seed) % 256, (seed * 7) % 256)) for x in range(w)))
    raw = b"".join(rows)

    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    seed = int(time.time()) % 200
    png = f"/tmp/ppi-{seed}.png"
    open(png, "wb").write(png_bytes(seed))
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    targets = lambda s: s.snapshot().get("targets") or {}
    pics = lambda s: s.snapshot("home.photos.count") or 0

    def os_clip(data):
        with tempfile.NamedTemporaryFile(delete=False, suffix=".png") as f:
            f.write(data)
        subprocess.run(["xclip", "-selection", "clipboard", "-t", "image/png", "-i", f.name], check=True, timeout=10)
        time.sleep(0.5)

    def names_here(s):
        js = "async f => (await (await fetch('api/photos?folder=' + encodeURIComponent(f) + '&sort=taken')).json()).photos.map(p => p.name)"
        return s.pg.evaluate(js, s.snapshot("home.photos.folder"))

    def empty_xy(s):
        t = targets(s)
        bg = t.get("photos:bg")
        rs = [r for k, r in t.items() if k.startswith("photos:tile:")]
        if not bg:
            return None
        return (bg[0], max(r[1] for r in rs) + 250) if rs else (bg[0], bg[1] + 100)

    def bg_menu(s):
        for _ in range(4):
            s.wait_for(lambda: not s.snapshot("home.photos.loading"), secs=15)
            xy = empty_xy(s)
            if xy:
                s.right_click_xy(*xy)
            if s.wait_for(lambda: bool(s.snapshot("home.photos.bgMenuOpen")), secs=3):
                time.sleep(1.5)
                if s.snapshot("home.photos.bgMenuOpen"):
                    return True
        return False

    def photos_on(s):
        s.open("drive")
        s.hook("home:photos", on=True)
        time.sleep(2)
        s.hook("home:photos:enable")
        time.sleep(4)
        s.wait_for(lambda: "photos:new" in targets(s), secs=20)

    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in()
        photos_on(s)
        # 1. Seed: one picture through the Upload photos picker.
        s.click_text("photos:new")
        if not s.wait_for(lambda: "Upload photos" in targets(s), secs=10):
            time.sleep(2)
            s.click_text("photos:new")
            s.wait_for(lambda: "Upload photos" in targets(s), secs=10)
        s.upload(png, target="Upload photos")
        check("1 seed picture", bool(s.wait_for(lambda: pics(s) and "photos:tile:0" in targets(s), secs=30)), f"pics={pics(s)}")
        # 2. Ctrl+V with a picture on the computer's clipboard.
        n0 = pics(s)
        os_clip(png_bytes(seed + 1))
        s.key("ctrl+v")
        got = s.wait_for(lambda: pics(s) == n0 + 1, secs=20)
        nm = names_here(s)
        check("2 Ctrl+V uploads the picture", bool(got) and any(n.startswith("Pasted image ") for n in nm),
              f"pics {n0} -> {pics(s)} photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-2-ctrl-v")
        # 3. After a reload (no Starbase copy): the menu's Paste shows the shared card.
        s.pg.reload()
        time.sleep(4)
        photos_on(s)
        os_clip(png_bytes(seed + 2))
        check("3a background menu opens", bg_menu(s))
        s.click_text("Paste")
        shown = s.wait_for(lambda: bool(s.snapshot("home.pastePromptShown")), secs=5)
        check("3b menu Paste shows 'Press Ctrl+V now'", bool(shown) and "paste prompt" in targets(s),
              f"shown={s.snapshot('home.pastePromptShown')} photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-3-prompt")
        # 4. Ctrl+V while the card waits.
        n1 = pics(s)
        s.key("ctrl+v")
        got = s.wait_for(lambda: pics(s) == n1 + 1, secs=20)
        check("4 Ctrl+V after the card pastes and closes it", bool(got) and not s.snapshot("home.pastePromptShown"),
              f"pics {n1} -> {pics(s)} shown={s.snapshot('home.pastePromptShown')} photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-4-pasted")
        # 5. Keyboard still with the page.
        s.key("ctrl+a")
        check("5 keys still reach the grid", bool(s.wait_for(lambda: len(s.snapshot("home.photos.albums.selected") or []) > 0, secs=5)),
              f"selected={s.snapshot('home.photos.albums.selected')}")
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
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/photos-paste-input", pyname="p.py", shots_to=shots))
