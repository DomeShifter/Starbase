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

Run: python3 testing/photos-paste-input.py --testn N --browser chromium|firefox [--layout ru]
  --layout: a keyboard layout without Latin letters (xkb name). The keys are pressed by their place, so V types a Russian letter.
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
    layout = argv[argv.index("--layout") + 1] if "--layout" in argv else ""
    # The keys with V and A by their number: a name would let xdotool look for a layout that has the letter.
    key_v, key_a = ("ctrl+55", "ctrl+38") if layout else ("ctrl+v", "ctrl+a")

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

    def empty_xys(s):
        """Candidate empty spots (targets are centres): right of the last tile, below it, the page's right part."""
        t = targets(s)
        bg = t.get("photos:bg")
        rs = [r for k, r in t.items() if k.startswith("photos:tile:")]
        if not bg:
            return []
        if not rs:
            return [(bg[0], bg[1] + 100)]
        last = max(rs, key=lambda r: (r[1], r[0]))
        return [(last[0] + 300, last[1]), (last[0] + 200, last[1]), (last[0] + 120, last[1]), (bg[0], last[1] + 120), (bg[0], last[1] + 250)]

    def bg_menu(s):
        for _ in range(3):
            s.wait_for(lambda: not s.snapshot("home.photos.loading"), secs=15)
            s.pg.mouse.move(700, 400); s.pg.mouse.wheel(0, 20000); time.sleep(1.2)  # bottom of the grid: empty space after the last row
            for xy in empty_xys(s):
                vp = s.pg.viewport_size or {'width': 1280, 'height': 720}
                if not (5 < xy[0] < vp['width'] - 10 and 80 < xy[1] < vp['height'] - 20):
                    continue
                s.right_click_xy(*xy)
                if s.wait_for(lambda: bool(s.snapshot("home.photos.bgMenuOpen")) and "Copy" not in targets(s), secs=2):
                    time.sleep(1.5)
                    if s.snapshot("home.photos.bgMenuOpen"):
                        print(br, "menu opened at", xy, flush=True)
                        return True
        return False

    def photos_on(s):
        s.open("drive")
        s.hook("home:photos", on=True)
        time.sleep(2)
        s.hook("home:photos:enable")
        time.sleep(4)
        s.wait_for(lambda: "photos:new" in targets(s) and "photos:bg" in targets(s), secs=30)

    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in()
        if layout:
            # Only now that the browser is open: the X server forgets the layout when its last program closes.
            subprocess.run(["setxkbmap", "-layout", layout], check=True, timeout=10)
            time.sleep(1)
            s.key("Escape")
        mode = argv[argv.index("--mode") + 1] if "--mode" in argv else "card"
        print(br, "MODE", mode, "LAYOUT", layout or "as it is", flush=True)
        if mode == "card":
            # The plain-http case: the page is not a secure context, so the menu cannot read the clipboard.
            s.pg.context.add_init_script("Object.defineProperty(window, 'isSecureContext', {value: false})")
        elif br == "chromium":
            # The https case: Chromium asks before a page reads the clipboard; answer "Allow".
            s.pg.context.grant_permissions(["clipboard-read", "clipboard-write"])
        photos_on(s)
        # 1. Seed: one picture through the Upload photos picker.
        nbefore = len(names_here(s))
        for _try in range(3):  # a click that opens no chooser closes the menu: open it again each time (chromium, prod 3 Dec)
            s.click_text("photos:new")
            if not s.wait_for(lambda: "Upload photos" in targets(s), secs=10):
                continue
            try:
                s.upload(png, target="Upload photos", attempts=1); break
            except AssertionError:
                time.sleep(2)
        pasted = lambda: len([n for n in names_here(s) if n.startswith("Pasted image ")])
        seeded = s.wait_for(lambda: len(names_here(s)) > nbefore and "photos:tile:0" in targets(s), secs=30)
        check("1 seed picture", bool(seeded), f"names {nbefore} -> {len(names_here(s))}")
        # Filler so the grid overflows the window (the wheel smoke check needs something to scroll).
        n_seed = len(names_here(s))
        if n_seed < 40:
            fill = s.pg.evaluate("""async ([f, seed, n]) => { let ok = 0;
              for (let i = 0; i < n; i++) { const w = 40, h = 30, c = document.createElement('canvas'); c.width = w; c.height = h;
                const g = c.getContext('2d'); g.fillStyle = `rgb(${(seed*7+i*19)%256},${(i*37)%256},${(seed+i*53)%256})`; g.fillRect(0, 0, w, h);
                g.fillStyle = '#fff'; g.fillText(String(i), 4, 20);
                const b = await new Promise(r => c.toBlob(r, 'image/png'));
                const r = await fetch('api/files?folder=' + encodeURIComponent(f) + '&name=' + encodeURIComponent('fill-' + seed + '-' + i + '.png') + '&as_is=1', {method: 'POST', body: b});
                if (r.ok) ok++; }
              return ok; }""", [s.snapshot("home.photos.folder"), seed, 30])
            check("1b filler pictures uploaded", fill == 30, f"ok={fill}")
            s.pg.reload(); time.sleep(4); photos_on(s)
            check("1c filler indexed and shown", bool(s.wait_for(lambda: pics(s) >= n_seed + 30, secs=120)), f"count={pics(s)} want {n_seed + 30}")
        time.sleep(3)
        # 2. Ctrl+V with a picture on the computer's clipboard.
        n0 = pasted()
        os_clip(png_bytes(seed + 1))
        s.pg.evaluate("window.addEventListener('keydown', e => { window.__lastKey = e.key; }, true)")
        s.key(key_v)
        got = s.wait_for(lambda: pasted() == n0 + 1, secs=45)
        typed = s.pg.evaluate("window.__lastKey")
        print(br, "THE V KEY TYPES", ascii(typed), flush=True)
        if layout and (not typed or typed.isascii()):
            print("INVALID: the keyboard layout", layout, "is not on, nothing was tested", flush=True)
            sys.exit(3)
        check("2 Ctrl+V uploads exactly one picture", bool(got) and pasted() == n0 + 1,
              f"pasted {n0} -> {pasted()} photoPaste={s.snapshot('home.photoPaste')}")
        s.shot(f"{br}-2-ctrl-v")
        # 3. After a reload (no Starbase copy): the menu's Paste shows the shared card.
        s.pg.reload()
        time.sleep(4)
        photos_on(s)
        os_clip(png_bytes(seed + 2))
        print(br, "bg", targets(s).get("photos:bg"), "tile0", targets(s).get("photos:tile:0"), "last", [v for k, v in targets(s).items() if k.startswith("photos:tile:")][-1:], flush=True)
        # A full last row has no empty space to right-click (prod run 3 Dec: 32 pictures = 8 full rows of 4): top up one picture.
        cols = len({round(v[0]) for k, v in targets(s).items() if k.startswith("photos:tile:")}) or 1
        if pics(s) % cols == 0:
            s.pg.evaluate("""async ([f, seed]) => { const c = document.createElement('canvas'); c.width = 40; c.height = 30;
              const g = c.getContext('2d'); g.fillStyle = `rgb(${(seed*3)%256},90,160)`; g.fillRect(0, 0, 40, 30);
              const b = await new Promise(r => c.toBlob(r, 'image/png'));
              await fetch('api/files?folder=' + encodeURIComponent(f) + '&name=' + encodeURIComponent('fill-' + seed + '-extra.png') + '&as_is=1', {method: 'POST', body: b}); }""", [s.snapshot("home.photos.folder"), seed])
            s.pg.reload(); time.sleep(4); photos_on(s); os_clip(png_bytes(seed + 2))
            print(br, "topped up: columns", cols, "pictures now", pics(s), flush=True)
        ok3a = bg_menu(s)
        if not ok3a:
            rs = [v for k, v in targets(s).items() if k.startswith("photos:tile:")]
            print(br, "3a tiles", len(rs), "ys", sorted({round(v[1]) for v in rs}), "empty_xys", empty_xys(s), flush=True)
            s.shot(f"{br}-3a-no-menu")
        check("3a background menu opens", ok3a)
        pm0 = pasted()
        s.click_text("Paste")
        time.sleep(1.5)
        shown = bool(s.snapshot("home.pastePromptShown"))
        via = s.snapshot("home.photoPaste")
        print(br, "MENU PASTE path:", "card" if shown else "direct", "photoPaste=", via, flush=True)
        if shown != (mode == "card" or br == "firefox"):  # Firefox denies the read here and falls back to the card
            check("3b menu Paste takes the route for this mode", False, f"mode={mode} cardShown={shown}")
        if shown:
            check("3b menu Paste shows 'Press Ctrl+V now'", "paste prompt" in targets(s), f"photoPaste={via}")
            s.shot(f"{br}-3-prompt")
            # 4. Ctrl+V while the card waits.
            s.key(key_v)
            got = s.wait_for(lambda: pasted() == pm0 + 1, secs=20)
            check("4 Ctrl+V after the card pastes and closes it", bool(got) and not s.snapshot("home.pastePromptShown"),
                  f"pasted {pm0} -> {pasted()} shown={s.snapshot('home.pastePromptShown')} photoPaste={s.snapshot('home.photoPaste')}")
        else:
            got = s.wait_for(lambda: pasted() == pm0 + 1, secs=20)
            print(br, "PASTED NAMES", [n for n in names_here(s) if n.startswith("Pasted image ")][-4:], "keys", {k: v for k, v in (s.snapshot("home") or {}).items() if "aste" in k} if isinstance(s.snapshot("home"), dict) else None, flush=True)
            check("3b/4 menu Paste read the clipboard directly and uploaded exactly one picture", bool(got), f"pasted {pm0} -> {pasted()} photoPaste={via}")
        s.shot(f"{br}-4-pasted")
        # 5. Keyboard still with the page.
        s.key(key_a)
        check("5 keys still reach the grid", bool(s.wait_for(lambda: len(s.snapshot("home.photos.albums.selected") or []) > 0, secs=5)),
              f"selected={s.snapshot('home.photos.albums.selected')}")
        # 6. Smoke: wheel-scroll the grid, click into it, type into search; and measured edges.
        s.key("Escape")
        t = targets(s)
        print(br, "EDGES search", t.get("photo-search"), "title", t.get("photos:page-title"), "bg", t.get("photos:bg"), "tile0", t.get("photos:tile:0"), flush=True)
        before = s.pg.screenshot()
        s.pg.mouse.move(700, 500); s.pg.mouse.wheel(0, 900); time.sleep(0.8)
        check("6a smoke: wheel changes the view", s.pg.screenshot() != before)
        s.pg.mouse.wheel(0, -2000); time.sleep(0.5)
        s.click_text("photo-search"); s.pg.keyboard.type("zzq", delay=40); time.sleep(1.5)
        check("6b smoke: typing reaches search", s.snapshot("home.photos.query") == "zzq", f"query={s.snapshot('home.photos.query')!r}")
        s.shot(f"{br}-6-search")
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
