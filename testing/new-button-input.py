#!/usr/bin/env python3
"""Real-input check for the common "+ New" button (Kanban cards #37, #44) and the Firefox media
controls bug (#38). Real mouse (xdotool) in a real browser, both Chromium and Firefox.

    python3 testing/new-button-input.py --testn N [--browser chromium|firefox] [--shots DIR]
(ships itself + ~/.claude/tools/starbase_ui.py to the build box and runs there under Xvfb; start the
 server with TESTN=N starsheets-testserver.sh up first. No seed needed: it uploads its own files.)

What it checks (every line prints what it compared):
  Drive   1. target "New" is in the top bar, left of the search bar ("drive:search"), same row.
          2. a click opens the menu (hook home.new.menu_open) with all of Drive's rows.
          3. "New folder" makes a folder; "Upload files…" uploads a file that shows in the list.
  Photos  4. target "photos:new" is in the same place as Drive's "New" (within 4 px).
          5. its menu has exactly "New folder" and "Upload photos"; no "photos:upload" target and
             no "Upload" row are left (the top-right Upload button is gone).
          6. "Upload photos" uploads a picture (home.photos.upload.total grows);
             "New folder" makes one more folder (home.folders grows by 1).
  Media   7. no <audio>/<video> exists on the page in Drive before anything was played.
          8. open a sound's preview, keep a reference to its <audio>, close the preview: the element
             is off the page, paused and EMPTY (networkState 0, no currentSrc). Before the fix it
             stayed loaded, which is what kept Firefox's media controls showing.
"""
import base64, json, os, sys, time

# A 1x1 PNG and a 0.1 s silent WAV, written at run time (no fixtures in the repo).
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==")


def wav(secs=0.1, rate=8000):
    n = int(secs * rate)
    head = b"RIFF" + (36 + n).to_bytes(4, "little") + b"WAVEfmt " + (16).to_bytes(4, "little") + (1).to_bytes(2, "little")
    head += (1).to_bytes(2, "little") + rate.to_bytes(4, "little") + rate.to_bytes(4, "little") + (1).to_bytes(2, "little")
    head += (8).to_bytes(2, "little") + b"data" + n.to_bytes(4, "little")
    return head + b"\x80" * n


DRIVE_ROWS = ["New spreadsheet", "New document", "New Kanban board", "From a template…", "New folder", "Upload files…"]
PHOTO_ROWS = ["New folder", "Upload photos"]
MEDIA_COUNT = "document.querySelectorAll('audio,video').length"


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    stamp = int(time.time())
    txt, png, snd = f"/tmp/newbtn-{stamp}.txt", f"/tmp/newbtn-{stamp}.png", f"/tmp/newbtn-{stamp}.wav"
    open(txt, "w").write("hello")
    # Photos stores identical pictures once: make this one unique.
    open(png, "wb").write(PNG + str(stamp).encode())
    open(snd, "wb").write(wav())
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    def targets(s):
        return s.snapshot().get("targets") or {}

    def names(s):
        return [f["name"] for f in (s.snapshot("home.files") or [])]

    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive")
        s.wait_for(lambda: "New" in targets(s), secs=30)
        # 7. nothing played yet: no media element at all.
        check("7 no media element at start-up", s.pg.evaluate(MEDIA_COUNT) == 0, f"count={s.pg.evaluate(MEDIA_COUNT)}")
        # 1. placement.
        t = targets(s)
        new, search = t.get("New"), t.get("drive:search")
        check("1 Drive New left of search, same row", bool(new and search) and new[0] < search[0] and abs(new[1] - search[1]) < 12, f"new={new} search={search}")
        s.shot(f"{br}-1-drive-bar")
        # 2. the menu.
        s.click_text("New")
        check("2 Drive menu open", s.snapshot("home.new.menu_open") is True)
        t = targets(s)
        missing = [r for r in DRIVE_ROWS if r not in t]
        check("2 Drive menu rows", not missing, f"compared {len(DRIVE_ROWS)} rows, missing={missing}")
        s.shot(f"{br}-2-drive-menu")
        # 3. New folder, then Upload files.
        folders0 = len(s.snapshot("home.folders") or [])
        s.click_text("New folder")
        got = s.wait_for(lambda: len(s.snapshot("home.folders") or []) == folders0 + 1, secs=10)
        check("3 Drive New folder", bool(got), f"folders {folders0} -> {len(s.snapshot('home.folders') or [])}")
        s.key("Escape")  # leave the rename box
        for path in (txt, snd):
            s.click_text("New")
            s.upload(path, target="Upload files…")
            got = s.wait_for(lambda: os.path.basename(path) in names(s), secs=15)
            check(f"3 Drive upload {os.path.basename(path)}", bool(got))
        drive_new = targets(s).get("New")

        # 8. a sound's preview lets go of its <audio> when closed.
        s.click_text("item:" + os.path.basename(snd))
        s.key("Return")
        got = s.wait_for(lambda: s.pg.evaluate("!!document.querySelector('audio[data-starbase-preview]')"), secs=15)
        check("8 audio preview opened", bool(got))
        if got:
            s.pg.evaluate("window.__newbtn_media = document.querySelector('audio[data-starbase-preview]')")
            time.sleep(1.5)
            s.shot(f"{br}-3-audio-preview")
            s.key("Escape")
            s.wait_for(lambda: s.pg.evaluate(MEDIA_COUNT) == 0, secs=10)
            st = s.pg.evaluate("(m => ({on_page: m.isConnected, paused: m.paused, net: m.networkState, src: m.currentSrc, attr: m.getAttribute('src')}))(window.__newbtn_media)")
            ok = (not st["on_page"]) and st["paused"] and st["net"] == 0 and not st["attr"]
            check("8 closed preview released its audio", ok, json.dumps(st))
            check("8 no media element left in Drive", s.pg.evaluate(MEDIA_COUNT) == 0)

        # Photos.
        s.hook("home:photos", on=True)
        time.sleep(2)
        if not s.wait_for(lambda: "photos:new" in targets(s), secs=10):
            s.hook("home:photos:enable")
        s.wait_for(lambda: "photos:new" in targets(s), secs=20)
        t = targets(s)
        pnew, psearch = t.get("photos:new"), t.get("photo-search")
        # 4. same place as Drive's.
        same = bool(pnew and drive_new) and abs(pnew[0] - drive_new[0]) <= 4 and abs(pnew[1] - drive_new[1]) <= 4
        check("4 Photos New in the same place as Drive's", same, f"photos={pnew} drive={drive_new}")
        check("4 Photos New left of search", bool(pnew and psearch) and pnew[0] < psearch[0], f"new={pnew} search={psearch}")
        # 5. no Upload button; the menu's two rows.
        check("5 no top-right Upload button", "photos:upload" not in t, "target photos:upload absent")
        s.shot(f"{br}-4-photos-bar")
        s.click_text("photos:new")
        check("5 Photos menu open", s.snapshot("home.new.menu_open") is True)
        t = targets(s)
        missing = [r for r in PHOTO_ROWS if r not in t]
        extra = [r for r in DRIVE_ROWS + ["Upload"] if r in t and r not in PHOTO_ROWS]
        check("5 Photos menu rows", not missing and not extra, f"compared {len(PHOTO_ROWS)} rows, missing={missing} extra={extra}")
        s.shot(f"{br}-5-photos-menu")
        # 6. Upload photos, then New folder.
        total0 = s.snapshot("home.photos.upload.total") or 0
        s.upload(png, target="Upload photos")
        got = s.wait_for(lambda: (s.snapshot("home.photos.upload.total") or 0) > total0, secs=15)
        check("6 Photos upload", bool(got), f"upload.total {total0} -> {s.snapshot('home.photos.upload.total')}")
        folders0 = len(s.snapshot("home.folders") or [])
        s.click_text("photos:new")
        s.click_text("New folder")
        got = s.wait_for(lambda: len(s.snapshot("home.folders") or []) == folders0 + 1, secs=10)
        check("6 Photos New folder", bool(got), f"folders {folders0} -> {len(s.snapshot('home.folders') or [])}")
        s.shot(f"{br}-6-photos-after")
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
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/new-button-input", pyname="p.py", shots_to=shots))
