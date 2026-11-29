#!/usr/bin/env python3
"""Real input for the avatar (user picture) editor, Chromium and Firefox, on an isolated test instance.

Clicks: your icon -> the pencil on the big icon -> Choose a picture (file chooser) -> drag, turn -> Save;
then replace, Remove picture and Cancel. Checks the saved picture's pixels through the browser, that the
server keeps one small JPEG, that another person can see it and a signed-out request cannot.

    python3 testing/avatar-input.py --testn <n>
    starbase-prod-check.py testing/avatar-input.py --browser '{browser}'    (PROD mode: claude only)

PROD mode (STARBASE_PROD set, see starbase-helper-rules.md): production has one account (claude), so the picture is
tested on claude (never a hard-coded "ada": that gave 404 -> KeyError 'type' on 2026-11-29), the bob checks are skipped,
and a picture that claude already has is never deleted (the run stops with a PROD-SKIP line instead).
"""

import argparse
import os
import struct
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zlib
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

PROD = bool(os.environ.get("STARBASE_PROD"))
WORK = Path("/tmp/avatar-input")
RED, GREEN, BLUE, WHITE = (255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 255)


def quarters_png(w=600, h=400):
    """Red top left, green top right, blue bottom left, white bottom right (plain Python, no Pillow)."""
    rows = b""
    for y in range(h):
        left, right = (RED, GREEN) if y < h // 2 else (BLUE, WHITE)
        rows += b"\x00" + bytes(left) * (w // 2) + bytes(right) * (w - w // 2)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def name_of(rgb):
    r, g, b = (c > 128 for c in rgb[:3])
    return {(True, False, False): "red", (False, True, False): "green", (False, False, True): "blue", (True, True, True): "white"}.get((r, g, b), str(rgb))


PIXELS_JS = """async ([url, points]) => {
  const r = await fetch(url, {cache: 'no-store'});
  if (r.status !== 200) return {status: r.status};
  const blob = await r.blob();
  const bmp = await createImageBitmap(blob);
  const c = document.createElement('canvas'); c.width = bmp.width; c.height = bmp.height;
  const g = c.getContext('2d'); g.drawImage(bmp, 0, 0);
  return {status: 200, type: r.headers.get('content-type'), bytes: blob.size, w: bmp.width, h: bmp.height,
          at: points.map(([x, y]) => Array.from(g.getImageData(Math.floor(x * bmp.width), Math.floor(y * bmp.height), 1, 1).data))};
}"""


def check(browser, testn):
    WORK.mkdir(parents=True, exist_ok=True)
    (WORK / "quarters.png").write_bytes(quarters_png())
    (WORK / "notes.png").write_bytes(b"this is not a picture")
    (WORK / "huge.png").write_bytes(quarters_png(8, 8) + b"\0" * (10 * 1024 * 1024 + 1))

    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive")
        # A standing listener keeps the file chooser intercepted: this dialog opens its chooser in the same frame
        # as the click, before a listener added just for one click has reached the browser.
        s.pg.on("filechooser", lambda chooser: None)
        mine = f"{s.base}/api/avatar/{s.user}"

        def state():
            return (s.snapshot("account") or {}).get("avatar") or {}

        def target(name):
            return (s.snapshot("targets") or {}).get(name)

        def saved_picture(points):
            got = s.pg.evaluate(PIXELS_JS, [mine, points])
            return got, [name_of(p) for p in got.get("at", [])]

        def choose(file):
            assert s.upload(str(WORK / file), target="avatar:choose")

        # Baseline: no picture (earlier runs may have left one).
        if PROD and s.pg.request.get(mine).status == 200:
            raise RuntimeError("PROD-SKIP: claude already has a picture; this run would delete it")
        assert s.pg.request.delete(s.base + "/api/avatar").ok
        s.open("drive")
        assert s.wait_for(lambda: state().get("mine") == "no", secs=15), f"baseline: {state()}"
        base = state()

        # 1. Your icon -> the pencil on the big icon -> the editor.
        s.click_text("account:avatar")
        assert s.wait_for(lambda: target("account:avatar-edit"), secs=6), "no pencil button on the menu's big icon"
        s.shot(f"{browser}-avatar-menu")
        s.click_text("account:avatar-edit")
        assert s.wait_for(lambda: state().get("editor"), secs=6), "the pencil did not open the editor"
        assert not target("Remove picture"), "Remove picture offered with no picture"

        # 2. Files that are refused, each with its own message; nothing is chosen.
        choose("notes.png")
        assert s.wait_for(lambda: "isn't a picture" in (state().get("error") or ""), secs=10), state()
        choose("huge.png")
        assert s.wait_for(lambda: "over 10 MB" in (state().get("error") or ""), secs=20), state()
        assert state().get("chosen") is None

        # 3. A real picture: shown under the round mask.
        choose("quarters.png")
        assert s.wait_for(lambda: (state().get("chosen") or {}).get("name") == "quarters.png", secs=15), state()
        assert state()["chosen"]["size"] == [600, 400] and state()["error"] is None, state()
        s.shot(f"{browser}-avatar-editor")

        # 4. Turn right then left: back where it started (every turn is counted).
        for name, want in (("avatar:turn-right", 1), ("avatar:turn-right", 2), ("avatar:turn-left", 1), ("avatar:turn-left", 0), ("avatar:turn-left", 3), ("avatar:turn-right", 0)):
            s.click_text(name)
            assert s.wait_for(lambda: state()["chosen"]["turns"] == want, secs=5), (name, want, state())

        # 5. Drag the picture left: the square moves to the picture's right end (cx 0.5 -> about 0.667).
        x, y = s._locate("avatar:stage")
        s._at(x + 100, y)
        subprocess.run(["xdotool", "mousedown", "1"], check=True)
        for step in range(1, 9):
            s._at(x + 100 - step * 30, y)
            time.sleep(0.05)
        subprocess.run(["xdotool", "mouseup", "1"], check=True)
        assert s.wait_for(lambda: state()["chosen"]["cx"] > 0.66, secs=5), f"drag did not move the picture: {state()}"
        s.shot(f"{browser}-avatar-dragged")

        # 6. Save: the editor closes, the icon shows the picture, the server has a small square JPEG of the chosen part.
        s.click_text("Save")
        assert s.wait_for(lambda: state().get("saved") == base["saved"] + 1 and not state().get("editor"), secs=20), state()
        assert s.wait_for(lambda: state().get("mine") == "yes", secs=15), state()
        points = [[0.1, 0.2], [0.4, 0.2], [0.1, 0.8], [0.4, 0.8]]
        got, colours = saved_picture(points)
        assert (got["status"], got["type"], got["w"], got["h"]) == (200, "image/jpeg", 256, 256), got
        assert got["bytes"] < 40_000, got["bytes"]
        # Centred, (0.4, 0.2) would be red; dragged to the right end it is green.
        assert colours == ["red", "green", "blue", "white"], colours
        first = s.pg.request.get(mine).body()
        s.shot(f"{browser}-avatar-saved")

        # 7. Who can see it: another signed-in person yes, a signed-out request no.
        import http.cookiejar
        import json

        if PROD:
            print("INFO PROD: bob checks skipped (need a second user); the single-user checks stand", flush=True)
        else:
            bob = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
            login = urllib.request.Request(s.base + "/api/login", json.dumps({"username": "bob", "password": "bobspassword"}).encode(), {"Content-Type": "application/json"})
            assert bob.open(login, timeout=10).status == 200
            assert bob.open(mine, timeout=10).status == 200
            try:
                bob.open(urllib.request.Request(s.base + "/api/avatar/ada", b"x", method="POST"), timeout=10)
                raise AssertionError("someone else's picture was writable")
            except urllib.error.HTTPError as e:
                assert e.code in (404, 405), e.code
        # To look at (not asserted): the sharing dialog, the account menu and the Sheets top bar with the picture.
        for name, clicks in (("share", [("Sample deck", 3), ("Share…", 1)]), ("menu", [("account:avatar", 1)])):
            try:
                s.open("drive")
                for text, button in clicks:
                    if text == "Sample deck":  # the first file's tile (the canvas has no text to find)
                        s.right_click_xy(388, 340)
                        s.shot(f"{browser}-avatar-file-menu")
                    else:
                        s.click_text(text, button=button)
                    time.sleep(1.5)
                s.shot(f"{browser}-avatar-{name}")
            except AssertionError as e:
                print(f"look-at shot {name} not taken: {e}", flush=True)
        s.open("sheets")
        time.sleep(3)
        s.shot(f"{browser}-avatar-sheets")
        s.open("drive")
        assert s.wait_for(lambda: state().get("mine") == "yes", secs=15), state()
        base = dict(state(), saved=state()["saved"] - 1)  # the counters start again on a reload
        try:
            urllib.request.urlopen(mine, timeout=10)
            raise AssertionError("a signed-out request got the picture")
        except urllib.error.HTTPError as e:
            assert e.code == 401, e.code

        # 8. Replace it (turned once): the old picture is gone, the new one is different.
        s.hook("account:avatar")
        assert s.wait_for(lambda: state().get("editor"), secs=6)
        assert s.wait_for(lambda: target("Remove picture"), secs=6), "Remove picture not offered"
        choose("quarters.png")
        assert s.wait_for(lambda: state().get("chosen"), secs=15)
        s.click_text("avatar:turn-right")
        assert s.wait_for(lambda: state()["chosen"]["turns"] == 1, secs=5)
        s.click_text("Save")
        assert s.wait_for(lambda: state().get("saved") == base["saved"] + 2 and not state().get("editor"), secs=20), state()
        got, colours = saved_picture([[0.2, 0.2], [0.8, 0.2], [0.2, 0.8], [0.8, 0.8]])
        assert colours == ["blue", "red", "white", "green"], colours
        assert s.pg.request.get(mine).body() != first

        # 9. Cancel keeps the saved picture.
        s.hook("account:avatar")
        assert s.wait_for(lambda: state().get("editor"), secs=6)
        choose("quarters.png")
        assert s.wait_for(lambda: state().get("chosen"), secs=15)
        # Zoom: the mouse wheel over the picture zooms in.
        before = state()["chosen"]["zoom"]
        s._at(*s._locate("avatar:stage"))
        subprocess.run(["xdotool", "click", "--repeat", "3", "--delay", "80", "4"], check=True)
        assert s.wait_for(lambda: state()["chosen"]["zoom"] > before, secs=5), f"the wheel did not zoom: {state()}"
        s.shot(f"{browser}-avatar-zoomed")
        s.click_text("Cancel")
        assert s.wait_for(lambda: not state().get("editor"), secs=6)
        assert saved_picture([[0.2, 0.2]])[1] == ["blue"]

        # 10. Remove picture: back to the coloured letter.
        s.hook("account:avatar")
        assert s.wait_for(lambda: target("Remove picture"), secs=6)
        s.click_text("Remove picture")
        assert s.wait_for(lambda: state().get("removed") == base["removed"] + 1, secs=15), state()
        assert s.pg.request.get(mine).status == 204
        assert s.wait_for(lambda: state().get("mine") == "no", secs=15), state()
        s.shot(f"{browser}-avatar-removed")
    print(f"PASS {browser}: avatar editor (refused files 2, turns 6, drag, save, replace, cancel, remove{'' if PROD else '; seen by bob, not signed out'})", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, default=None)  # not needed in PROD mode
    parser.add_argument("--browser", default="")  # one browser (starbase-prod-check.py passes it); default both
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/avatar-input", shots_to=str(Path.home() / ".cache/starbase-shots/avt")))
    for browser in ([args.browser] if args.browser in ("chromium", "firefox") else ["chromium", "firefox"]):
        check(browser, args.testn)
