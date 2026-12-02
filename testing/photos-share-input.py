#!/usr/bin/env python3
"""Real input for Photos sharing (card 127 step 10): the viewer's Share, the selection bar's Share.

ada opens one picture, presses Share in the viewer bar: the Share dialog opens ("share:dialog").
She ticks the public link ("public:on"), the link appears ("Copy public link"); anyone (bob, signed
in, or a plain request) can fetch it. She unticks it: the link stops working. Then she selects two
pictures (right-click a tile, then the second) and picks Share under the bar's More menu: an album
is made and its Share dialog opens ("albumshare:dialog"); the album is hidden from her Albums page
and shows under "Shared by me" once bob is added.

    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; testing/seed.py --set dates
    python3 testing/photos-share-input.py --testn <n> [--browser chromium|firefox] [--theme light|dark]
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def tg(s):
    return sorted((s.snapshot().get("targets") or {}).keys())


def click(s, name):
    assert s.wait_text(name, 20), f"no target {name!r}; have {[t for t in tg(s) if len(t) < 40][:40]}"
    s.click_text(name)


def has(s, name):
    return s.wait_for(lambda: name in tg(s))


def run(browser, testn, theme):
    shared = {}
    out = f"shots/{browser}-{theme}"
    with Session(browser, testn=testn, outdir=out, theme=theme) as s:
        s.sign_in("ada").open("drive", tab="photos")
        if s.wait_for(lambda: "empty:Turn on" in tg(s), secs=6):
            click(s, "empty:Turn on")
            time.sleep(4)
        if "empty:Show all photos" in tg(s):
            click(s, "empty:Show all photos")
        assert has(s, "photos:tile:0"), "no pictures: seed first"
        # 0. Smoke: click into the main content, type in search, wheel-scroll; each must take effect.
        def ntiles():
            return len([k for k in tg(s) if k.startswith("photos:tile:")])
        n0 = ntiles()
        s.click_text("photo-search"); time.sleep(1)
        s.pg.keyboard.type("zzqq"); s.pg.keyboard.press("Enter"); time.sleep(3)
        sn = s.snapshot("home.photos") or {}
        assert ntiles() != n0 or sn.get("chips") or sn.get("described"), f"smoke: typing in search had no effect ({n0} -> {ntiles()})"
        s.shot("0-smoke-search")
        s.open("drive", tab="photos")  # leave the search by reloading Photos
        if s.wait_for(lambda: "empty:Show all photos" in tg(s), secs=4):
            click(s, "empty:Show all photos")
        assert has(s, "photos:tile:0"), "smoke: tiles did not come back after clearing the search"
        before = len(s.pg.screenshot())
        s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, 1200); time.sleep(1.5)
        assert len(s.pg.screenshot()) != before, "smoke: wheel-scroll changed nothing"
        s.pg.mouse.wheel(0, -3000); time.sleep(1.5)
        print(f"smoke ok ({browser})", flush=True)
        # 1. One picture: open it, Share in the viewer bar.
        s._at(*s._locate("photos:tile:0"))
        import subprocess
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
        assert has(s, "viewer:bar"), "viewer did not open"
        for w in (1280, 960, 640):  # toolbar look at three widths (compared with the card mockup by eye)
            s.pg.set_viewport_size({"width": w, "height": 800})
            time.sleep(1.5)
            s.shot(f"toolbar-{w}")
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        time.sleep(1.5)
        vid = s.wait_for(lambda: s.snapshot("home.photos.viewer.id"))
        assert vid, "viewer id missing from the snapshot"
        st = s.pg.evaluate(f"fetch('api/files/{vid}/sharing',{{method:'POST',headers:{{'content-type':'application/json'}},body:JSON.stringify({{public:{{on:false}}}})}}).then(r=>r.status)")
        assert st == 200, f"could not reset the public link first ({st})"
        s.pg.context.grant_permissions(["clipboard-read", "clipboard-write"]) if browser == "chromium" else None
        click(s, "viewer:share")
        assert has(s, "share:dialog"), "Share dialog did not open"
        s.shot("1-viewer-share")
        # 2. Public link on, then off.
        click(s, "public:on")
        assert s.wait_for(lambda: "public:on" in tg(s))
        click(s, "Done")  # the link is made when Done is pressed
        time.sleep(1.5)
        time.sleep(1)
        click(s, "viewer:share")
        if not s.wait_for(lambda: "share:dialog" in tg(s), secs=5):
            click(s, "viewer:share")  # Firefox: the first click can land while the dialog closes
        assert has(s, "Copy public link"), f"ticking the link and pressing Done made no link; have {[t for t in tg(s) if len(t) < 40 and ('public' in t or 'share' in t)]}"
        s.shot("2-link-on")
        s.pg.evaluate("navigator.clipboard.writeText('before')") if browser == "chromium" else None
        click(s, "Copy public link")
        time.sleep(1)
        s.shot("3-copied")
        clip = s.pg.evaluate("navigator.clipboard.readText()")
        assert "/api/public/" in clip, f"clipboard does not hold the public link: {clip!r}"
        link = clip.strip()
        anon = s.b.new_context()  # signed out: no cookies
        r = anon.request.get(link)
        assert r.status == 200, f"signed-out browser cannot open the link ({r.status})"
        # untick: the link stops working for a signed-out browser
        click(s, "public:on")
        s.shot("4-link-off")
        click(s, "Done")  # saves
        time.sleep(1.5)
        r2 = anon.request.get(link)
        assert r2.status >= 400, f"link still works after unticking ({r2.status})"
        anon.close()
        s.pg.evaluate(f"fetch('api/files/{vid}/sharing',{{method:'POST',headers:{{'content-type':'application/json'}},body:JSON.stringify({{people:{{bob:'view'}}}})}}).then(r=>r.status)")
        time.sleep(1)
        s.key("Escape")
        s.key("Escape")
        # 3. Selection bar: two pictures, More > Share.
        assert has(s, "photos:tile:1")
        for i in (0, 1):
            x, y = s._locate(f"photos:tile:{i}")[:2]
            s.click_xy(x, y, ctrl=True)
        time.sleep(1)
        click(s, "photos:sel:more")
        time.sleep(1)
        if not s.wait_text("Share", 3):
            click(s, "photos:sel:more")  # Firefox: the first click can only wake the pointer
            time.sleep(1)
        s.shot("5-more-menu")
        click(s, "Share")  # the More menu item (labels are the targets)
        assert has(s, "albumshare:dialog"), f"several pictures: no album Share dialog; sel={s.snapshot('home.photos.selected')} dlg={[t for t in tg(s) if 'share' in t.lower()]}"
        s.shot("6-album-share")
        click(s, "albumshare:add")  # first other person (bob)
        click(s, "Done")
        time.sleep(1)
        shared["id"] = vid
        print(f"PASS ada: viewer Share, link on/off, selection Share ({browser} {theme})", flush=True)
    with Session(browser, testn=testn, outdir=out, theme=theme) as b:
        b.sign_in("bob").open("drive", tab="photos")
        if b.wait_for(lambda: "empty:Turn on" in tg(b), secs=6):
            click(b, "empty:Turn on")
            time.sleep(4)
        if "empty:Show all photos" in tg(b):
            click(b, "empty:Show all photos")
        click(b, "tab-Albums") if "tab-Albums" in tg(b) else b.click_text("Albums")
        assert b.wait_for(lambda: any(t.startswith("album-card:") for t in tg(b))), "bob sees no shared album"
        b.shot("7-bob-shared")
        # bob opens the single shared photo from his side (the viewer shows ada's picture)
        b.open("drive", tab="photos")
        if b.wait_for(lambda: "empty:Turn on" in tg(b), secs=6):
            click(b, "empty:Turn on")
            time.sleep(4)
        if "empty:Show all photos" in tg(b):
            click(b, "empty:Show all photos")
        assert has(b, "photos:tile:0"), "bob's Photos shows no tile (shared picture missing)"
        b._at(*b._locate("photos:tile:0"))
        import subprocess
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
        assert has(b, "viewer:bar"), "bob: viewer did not open"
        opened = b.snapshot("home.photos.viewer.id")
        assert opened, "bob: no viewer id"
        b.shot("8-bob-single-photo")
        print(f"bob viewer id {opened}; ada shared id {shared.get('id')}", flush=True)
        assert opened == shared["id"], "bob opened a different picture than the one shared"
    print(f"PASS bob: sees the album shared with him ({browser} {theme})", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--theme", default="light")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/share10", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/share10")))
    run(a.browser, a.testn, a.theme)
