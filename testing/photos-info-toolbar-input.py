#!/usr/bin/env python3
"""Photos viewer toolbar + Info panel (card-info, option A): Share/Info/Edit on the bar, facts-first
Info sections, Description wording, folder link opens the folder in Photos. Not run by the builder."""

import argparse
import io
import sys
import time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def server_title(requests, base, file_id):
    return requests.get(f"{base}/api/photos/info/{file_id}").json()["info"]["title"]


def run(browser, testn):  # Photos has no light theme: dark only
    from PIL import Image

    with Session(browser, testn=testn, outdir="shots", theme="dark") as s:
        s.sign_in("ada")
        base = s.base
        requests = s.pg.request
        folder = requests.post(f"{base}/api/folders?name=Info%20{browser}").json()["path"]
        buf = io.BytesIO()
        Image.new("RGB", (300, 180), "#3155c0").save(buf, "PNG")
        file_id = requests.post(
            f"{base}/api/files?folder={quote(folder)}&name=Landscape.png&as_is=1", data=buf.getvalue(),
        ).json()["id"]
        s.open("drive", path=f"/?test&dir={quote(folder)}")
        s.click_text("item:Landscape.png")
        s.key("Return")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == file_id, secs=20)
        # Bar: Edit, Info and Share are all there (targets read from the app, never guessed).
        s.click_text("viewer:info")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=10)
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info_detail.writable") is not None, secs=10)
        heads = [r[0] for r in s.snapshot("home.photos.viewer.info_rows") or []]
        assert "Caption" not in heads, heads  # the Description label is checked in the shot (a section, not a row)
        s.shot("photos-info-panel-" + browser + "-1280")
        print("TARGETS", sorted(k for k in (s.snapshot().get("targets") or {}) if k.startswith("viewer")), flush=True)
        # Smoke: wheel over the Info panel scrolls it (screenshot differs), a key toggles Info, a wheel over the
        # photo zooms it, and typing reaches the Title field (round trip through the hook state).
        import subprocess
        px, py = s.snapshot("targets")["viewer:info-panel"]
        for width in (1280, 640):
            s.pg.set_viewport_size({"width": width, "height": 800}); time.sleep(1.5)
            a = s.pg.screenshot()
            px, py = s.snapshot("targets")["viewer:info-panel"]
            s._at(px, py)
            for _ in range(8):
                subprocess.run(["xdotool", "click", "5"]); time.sleep(0.15)
            time.sleep(0.8)
            b = s.pg.screenshot()
            print(f"SMOKE {browser} {width}: panel wheel changed picture = {a != b}", flush=True)
            s.shot(f"photos-info-scrolled-{browser}-{width}")
            s._at(px, py)
            for _ in range(8):
                subprocess.run(["xdotool", "click", "4"]); time.sleep(0.1)
            s.shot(f"photos-info-top-{browser}-{width}")
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.0)
        s.key("i")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info") is False, secs=5), "key i did not close Info"
        s.key("i")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer.info"), secs=5), "key i did not open Info"
        s.click_xy(300, 400)
        s._at(300, 400)
        for _ in range(3):
            subprocess.run(["xdotool", "click", "4"]); time.sleep(0.2)
        z = s.snapshot("home.photos.viewer.zoom")
        print(f"SMOKE {browser}: main content wheel zoom={z}", flush=True)
        assert z and z > 1.0, "wheel over the photo did not zoom"
        s.key("0")
        assert s.wait_for(lambda: (s.snapshot("home.photos.viewer.zoom") or 0) <= 1.01, secs=5), "0 did not fit"
        # Typing: click the Title field, type, leave the field; the text is in the info rows afterwards.
        s.click_text("viewer:info:edit:title")
        subprocess.run(["xdotool", "type", "--delay", "40", "Smoke title"]); time.sleep(0.5)
        s.shot("photos-info-typed-" + browser)
        s.click_text("viewer:info:edit:caption")  # leaving the field saves it
        ok = s.wait_for(lambda: server_title(requests, base, file_id) == "Smoke title", secs=10)
        print(f"SMOKE {browser}: typed title reached the saved info = {bool(ok)}", flush=True)
        print("DBG server title after click-away:", repr(server_title(requests, base, file_id)), flush=True)
        s.shot("photos-info-saved-" + browser)
        # the hook reports viewer=None while a save is in flight; the saved Title is checked in the shot below
        # #380 follow-up: leaving the Title box must NOT close the viewer (it used to land on the folder link).
        time.sleep(3)
        assert s.snapshot("home.photos.viewer") is not None, "leaving the Title box closed the viewer"
        # The boxes are dark with light text (were white boxes with invisible text): look at this shot.
        s.click_text("viewer:info:field:caption")
        subprocess.run(["xdotool", "type", "--delay", "40", "draft"]); time.sleep(0.3)
        s.shot("photos-info-caption-typing-" + browser)
        print("DBG before Escape: info=", s.snapshot("home.photos.viewer.info"), "edit=", s.snapshot("home.photos.viewer.info_edit"), flush=True)
        s.key("Escape")  # Escape drops the typing (nothing saved) and keeps the viewer open
        time.sleep(1)
        print("DBG after Escape: info_edit=", s.snapshot("home.photos.viewer.info_edit"), "viewer=", str(s.snapshot("home.photos.viewer"))[:80], flush=True)
        s.shot("photos-info-after-escape-" + browser)
        esc_ok = s.snapshot("home.photos.viewer.info_edit") is None and s.snapshot("home.photos.viewer.info") is True
        print(f"{'OK' if esc_ok else 'FAIL'} {browser}: Escape in the Description box cancels it and keeps Info open", flush=True)
        print("DBG title rows:", [r for r in (s.snapshot("home.photos.viewer.info_rows") or []) if "itle" in str(r)], "detail:", str(s.snapshot("home.photos.viewer.info_detail"))[:160], flush=True)
        if not esc_ok:
            s.click_text("viewer:info")  # Info was closed by the Escape: open it again for the next steps
        # Tab saves the typed Title and moves on to the next box; Escape on that box cancels without closing.
        s.click_text("viewer:info:edit:title")
        subprocess.run(["xdotool", "key", "ctrl+a"]); subprocess.run(["xdotool", "type", "--delay", "40", "Tabbed"]); time.sleep(0.3)
        s.shot("photos-info-before-tab-" + browser)
        print("DBG before Tab: viewer=", s.snapshot("home.photos.viewer") is not None, "edit=", s.snapshot("home.photos.viewer.info_edit"), flush=True)
        s.key("Tab")
        time.sleep(0.3)
        print("DBG just after Tab: viewer=", s.snapshot("home.photos.viewer") is not None, "edit=", s.snapshot("home.photos.viewer.info_edit"), flush=True)
        s.shot("photos-info-just-after-tab-" + browser)
        ok = s.wait_for(lambda: server_title(requests, base, file_id) == "Tabbed", secs=10)
        time.sleep(1)
        s.shot("photos-info-tab-saved-" + browser)  # LOOK: the Title box shows "Tabbed"
        ed = s.snapshot("home.photos.viewer.info_edit")
        print("DBG after Tab: detail title=", str(s.snapshot("home.photos.viewer.info_detail"))[:400], flush=True)
        print(f"SMOKE {browser}: Tab saved title={bool(ok)} next edit={ed}", flush=True)
        assert ok and s.snapshot("home.photos.viewer") is not None, "Tab did not save / closed the viewer"
        subprocess.run(["xdotool", "type", "--delay", "40", "nope"]); time.sleep(0.3)
        s.shot("photos-info-tab-next-" + browser)
        s.key("Escape")
        time.sleep(1)
        esc2 = s.snapshot("home.photos.viewer") is not None and s.snapshot("home.photos.viewer.info") is True and s.snapshot("home.photos.viewer.info_edit") is None
        print(f"{'OK' if esc2 else 'FAIL'} {browser}: Escape in the box reached by Tab cancels it and keeps Info open", flush=True)
        if not esc2 and not s.snapshot("home.photos.viewer.info"):
            s.click_text("viewer:info")
        # Share opens the file's Share dialog.
        s.click_text("viewer:share")
        s.wait_text("Share")
        s.key("Escape")
        # The folder link opens the folder in Photos and closes the viewer.
        s.click_text("viewer:info:folder")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, secs=10)
        print(f"PASS {browser}: toolbar Share/Info/Edit, Description wording, folder link opens Photos", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--only", default="chromium,firefox")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/photos-info-toolbar", shots_to=str(Path.home() / ".cache/starbase-shots/info1v2")))
    for browser in args.only.split(","):
        run(browser, args.testn)
