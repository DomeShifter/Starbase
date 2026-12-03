#!/usr/bin/env python3
"""Real-input check of card 167 (#494 + #499): Escape in a text box cancels the edit and never closes the panel around it
(shared check starbase_design::typing). Run through the kit:
  starbase-browser-kit run c167 testing/card167-escape-typing-input.py     (append `firefox` as an argument for Firefox)
Fresh account per run (no seeded data assumed): the script uploads its own picture. Per box: click it, type, ONE Escape ->
panel STAYS, box left; SECOND Escape -> panel closes. Photo viewer with no box focused: Escape closes the viewer.
Boxes: Photos Info title, Notes note title. Smoke: wheel-scroll + click into the grid.
Also: Sheets find/replace dialog (the find bar closes on Escape by design). The album Share dialog and the Drive menu drawer have no always-present text box (select + Add button; folder find only appears with many folders). People merge search needs face-detected pictures (not seedable in a fresh account): not covered here. Keep this script."""
import os, struct, sys, time, zlib
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session
from starbase_browser import CheckError

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def png(path, seed):
    w = h = 64
    raw = b"".join(b"\x00" + b"".join(bytes(((x * 3 + seed * 11) % 256, (y * 4 + seed * 7) % 256, (x + y + seed * 5) % 256)) for x in range(w)) for y in range(h))
    def ch(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(path, "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b""))


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def box_cycle(s, b, label, box, panel, typed_ok=True):
    """click box, type, Escape #1 -> panel stays; Escape #2 -> panel closes."""
    s.need_text(box)
    s.click_text(box); time.sleep(0.6)
    s.pg.keyboard.type(s.unique("x")[:12], delay=40); time.sleep(0.6)
    s.shot(f"c167-{b}-{label}-typing")
    s.pg.keyboard.press("Escape"); time.sleep(1.2)
    check(panel in tg(s), f"{b}: {label}: ONE Escape in the box keeps the panel ({panel})")
    s.shot(f"c167-{b}-{label}-after-escape")
    s.pg.keyboard.press("Escape"); time.sleep(1.2)
    check(panel not in tg(s), f"{b}: {label}: SECOND Escape closes the panel")


def run(b, base):
    with Session(b, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        # fresh account via the test owner (as the kit's fresh_user does), nothing seeded
        import json, secrets
        user, pw = "c167" + secrets.token_hex(3), "pw-" + secrets.token_hex(6)
        s.sign_in("ada")
        if os.environ.get("STARBASE_PROD"):  # production: one test account (claude), no user creation (2026-12-03)
            user = pw = None
        r = None if user is None else s.ctx.request.post(s.base + "/api/users", data=json.dumps({"username": user, "name": "C167", "password": pw}), headers={"content-type": "application/json"})
        if r is not None:
            assert r.status in (200, 201), f"create user {r.status}"
            s.sign_in(user, pw)
        s.open("drive", tab="photos")
        d = os.environ.get("SBK_SHOTS", "shots"); os.makedirs(d, exist_ok=True)
        pics = [f"{d}/c167-{i}.png" for i in range(2)]
        for i, p in enumerate(pics): png(p, i + 1)
        # pictures via the API (as seed.py does: as_is=1), then Photos shows them
        post = lambda path, body=b"": s.ctx.request.post(s.base + path, data=body, headers={"content-type": "application/octet-stream"})
        fr = post("/api/folders?name=c167pics"); assert fr.status in (200, 201), f"folder {fr.status}"
        folder = (fr.json() or {}).get("path") or "c167pics"
        for p in pics:
            r = post("/api/files?folder=%s&name=%s&as_is=1" % (folder, os.path.basename(p)), open(p, "rb").read()); assert r.status in (200, 201), f"upload {r.status}"
        assert post("/api/photos/enable?folder=" + folder).status in (200, 201, 204)
        s.open("drive", tab="photos")
        if not s.wait_for(lambda: "photos:tile:0" in tg(s), secs=60):
            raise CheckError("no picture tile after the upload")
        # smoke: wheel-scroll the grid and back, click a tile (opens the viewer)
        s.pg.mouse.move(700, 450); s.pg.mouse.wheel(0, 400); time.sleep(0.8); s.pg.mouse.wheel(0, -4000); time.sleep(1)
        check("photos:tile:0" in tg(s), f"{b}: grid still has tile 0 after a wheel scroll")
        s.click("photos:tile:0", expect=lambda: s.snapshot("home.photos.viewer") is not None)
        # Info title
        s.need_text("viewer:info")
        if "viewer:info-panel" not in tg(s):
            s.click_text("viewer:info"); time.sleep(1.5)
        box_cycle(s, b, "photos-info-title", "viewer:info:field:title", "viewer:info-panel")
        # viewer, no box focused: Escape closes the viewer
        s.pg.mouse.move(640, 400); s.shot(f"c167-{b}-viewer")
        s.pg.keyboard.press("Escape"); time.sleep(1.2)
        check(s.snapshot("home.photos.viewer") is None, f"{b}: Escape in the viewer with no box focused closes the viewer")
        # Notes: open a note card, click its title box
        s.open("drive"); time.sleep(3); s.click_text("bar:logo"); time.sleep(1); s.click_text("bar:app:notes"); time.sleep(3)
        s.need_text("notes:new-text"); s.click_text("notes:new-text"); s.pg.keyboard.type(s.unique("Body"), delay=30)
        s.click_text("notes:new-title"); s.pg.keyboard.type(s.unique("Title"), delay=30)
        s.click_text("notes:add"); s.need_text("notes:card:0")
        s.click_text("notes:card:0"); time.sleep(1)
        if "notes:note-title" in tg(s):
            box_cycle(s, b, "notes-note-title", "notes:note-title", "notes:note-title")
        else:
            check(False, f"{b}: notes: opening the card did not show notes:note-title")

        s.pg.set_viewport_size({"width": 1280, "height": 800})
        # Sheets: find bar box (bar stays), then the find/replace dialog box (dialog stays)
        s.open("sheets"); time.sleep(4); s.pg.mouse.click(640, 400); time.sleep(0.5)
        s.pg.keyboard.press("Control+f"); time.sleep(1.5)
        # the find BAR keeps its Escape = close (its tooltip says "Close (Esc)"); only the dialog box is a typing box
        s.pg.keyboard.press("Escape"); time.sleep(1)
        s.pg.keyboard.press("Control+h"); time.sleep(1.5)
        if "find:find" in tg(s):
            box_cycle(s, b, "sheets-find-replace", "find:with", "find:find")
        else:
            check(False, f"{b}: Ctrl+H did not open the find/replace dialog")


def main():
    base = os.environ.get("SBK_BASE")
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]  # prod-check adds --remote (2026-12-03)
    b = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")  # kit passes ARGS, not env
    run(b, base)
    print("FAILS:", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
