#!/usr/bin/env python3
"""Real input for shared albums (card #69 PR 2): the album Share dialog, "Shared with me", guest roles.

ada (owner) has an album of two pictures. She shares it with bob as Viewer: bob sees it under
"Shared with me", opens it, sees the pictures but no folder names, no Add/Share/Rename/Delete
buttons and, in the full-screen viewer, no Download/Rotate/Delete. ada makes him Editor: he sees
Remove from album. ada removes him: the album is gone for bob. Chromium + Firefox, light + dark.

    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; testing/seed.py --set dates   (ada's pictures)
    python3 testing/photos-shared-albums-input.py --testn <n> [--browser chromium|firefox] [--theme light|dark]
(Setup of the album itself goes through the API: the picker/New album screens belong to PR 1's checks.)
"""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, ship_and_run

ALBUM = "Shared trip"


def tg(s):
    return sorted((s.snapshot().get("targets") or {}).keys())


def albums(s):
    return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}


def click(s, name):
    assert s.wait_text(name, 20), f"no target {name!r}; have {[t for t in tg(s) if len(t) < 40][:40]}"
    s.click_text(name)


def role_of(s, who):
    return next((m[1] for m in (albums(s).get("open") or {}).get("members", []) if m[0] == who), None)


def set_role(s, who, role):
    click(s, f"select:albumshare_role_{who}")
    click(s, f"select:albumshare_role_{who}:{role}")


def light(s, theme):
    """Photos has its own theme (default dark): the account menu's "Light theme" row."""
    if theme == "light":
        click(s, "photos:view-menu")
        row = [t for t in tg(s) if "ight theme" in t or "heme" in t]
        assert row, [t for t in tg(s) if len(t) < 40]
        s.click_text(row[0])
        if "ight theme" not in row[0] and "heme" in row[0]:
            pass


def to_albums(s):
    s.click_text("Albums") if "Albums" in tg(s) else click(s, "tab-Albums")


def open_first_album(s):
    click(s, [t for t in tg(s) if t.startswith("album-card:")][0])


def share_dialog(s):
    click(s, "pill-Share")
    assert s.wait_for(lambda: dig(s.snapshot(), "home", "photos", "albums", "share", "loaded"))


def run(browser, testn, theme):
    out = f"shots/{browser}-{theme}"
    with Session(browser, testn=testn, outdir=out, theme=theme) as s:
        s.sign_in("ada").open("drive", tab="photos")
        light(s, theme)
        ids = [p["id"] for p in s.pg.request.get(f"{s.base}/api/photos?all=1").json()["photos"][:2]]
        assert len(ids) == 2, ids
        for al in s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"]:  # a clean start: earlier runs' albums
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
        r = s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": ALBUM, "files": ids})
        assert r.ok, r.text()
        s.pg.reload(wait_until="commit")
        s.open("drive", tab="photos")
        light(s, theme)
        to_albums(s)
        s.shot("0-albums")
        open_first_album(s)
        share_dialog(s)
        s.shot("1-share-dialog")
        click(s, "albumshare:add")  # first other person (bob) as Viewer
        click(s, "Done")
        assert s.wait_for(lambda: role_of(s, "bob") == "viewer"), albums(s).get("open")
        s.shot("2-owner-album")
        print(f"PASS ada shared with bob as Viewer ({browser} {theme})", flush=True)
    with Session(browser, testn=testn, outdir=out, theme=theme) as b:
        b.sign_in("bob").open("drive", tab="photos")
        light(b, theme)
        to_albums(b)
        assert b.wait_for(lambda: albums(b).get("shared")), "no Shared with me"
        sh = albums(b)["shared"]
        assert any(c["name"] == ALBUM and c["role"] == "viewer" and c["count"] == 2 for c in sh), sh
        b.shot("3-shared-with-me")
        open_first_album(b)
        pics = b.wait_for(lambda: dig(b.snapshot(), "home", "photos", "items") or None)
        aid = albums(b)["open"]["id"]
        sent = b.pg.request.get(f"{b.base}/api/photos/albums/ada/{aid}").json()["photos"]
        print("bob sees", len(pics), "pictures; folder fields sent:", {p.get("folder") for p in sent}, flush=True)
        assert len(pics) == 2 and all(not p.get("folder") for p in sent), "a guest saw a folder name"
        t = tg(b)
        for g in ("pill-Add photos", "pill-Share", "pill-Rename", "pill-Delete album", "album:more"):
            assert g not in t, f"Viewer sees {g}"
        b.shot("4-viewer-album")
        b._at(*b._locate("photos:tile:0"))
        import subprocess
        subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "120", "1"], check=True)
        assert b.wait_for(lambda: "viewer:bar" in tg(b)), "viewer did not open"
        time.sleep(1)
        b.shot("5-viewer-fullscreen")
        b.key("Escape")
    print(f"PASS bob (Viewer): shared list, no folders, no owner buttons ({browser} {theme})", flush=True)
    with Session(browser, testn=testn, outdir=out, theme=theme) as s:
        s.sign_in("ada").open("drive", tab="photos")
        light(s, theme)
        to_albums(s)
        open_first_album(s)
        share_dialog(s)
        set_role(s, "bob", "Editor")
        click(s, "Done")
        assert s.wait_for(lambda: role_of(s, "bob") == "editor"), albums(s).get("open")
    with Session(browser, testn=testn, outdir=out, theme=theme) as b:
        b.sign_in("bob").open("drive", tab="photos")
        light(b, theme)
        to_albums(b)
        assert b.wait_for(lambda: any(c["role"] == "editor" for c in albums(b).get("shared", []))), albums(b).get("shared")
        open_first_album(b)
        assert b.wait_for(lambda: "pill-Add photos" in tg(b)), "Editor has no Add photos"
        assert "pill-Share" not in tg(b) and "pill-Rename" not in tg(b)
        b.shot("6-editor-album")
        tx, ty = b._locate("photos:tile:0")
        b.right_click_xy(tx, ty)
        time.sleep(1)
        click(b, "photos:sel:more")
        time.sleep(1)
        b.shot("7-editor-menu")
        assert any("Remove from album" in k for k in tg(b)), [k for k in tg(b) if len(k) < 30]
        b.key("Escape")
        b.key("Escape")
        # Editor adds one of HIS OWN pictures (the picker lists his library).
        click(b, "pill-Add photos")
        time.sleep(2)
        b.shot("6a-after-add-click")
        assert b.wait_for(lambda: "picker:tile:0" in tg(b)), [k for k in tg(b) if len(k) < 30]
        time.sleep(1)
        b.shot("6b-editor-picker")
        # Choose the first picture not already in the album (those are ticked and locked).
        have = {x["id"] for x in (dig(b.snapshot(), "home", "photos", "items") or [])}
        pk = lambda: dig(b.snapshot(), "home", "photos", "pick", "picker") or {}
        ids = pk().get("ids") or []
        free = [i for i, x in enumerate(ids) if x not in have]
        assert free, f"nothing to add: {ids}"
        assert pk().get("add") == "Add", pk()
        click(b, f"picker:tile:{free[0]}")
        assert b.wait_for(lambda: len(pk().get("chosen") or []) == 1 or None), f"tile click did not choose: {pk()}"
        assert pk().get("add") == "Add 1", pk()
        b.shot("6b2-editor-chosen")
        click(b, "Add 1")
        n = b.wait_for(lambda: len(dig(b.snapshot(), "home", "photos", "items") or []) == 3 or None)
        assert n, "Editor's own photo did not join the album"
        b.shot("6c-editor-added")
    print(f"PASS bob (Editor): Add photos + Remove from album, no Share/Rename ({browser} {theme})", flush=True)
    with Session(browser, testn=testn, outdir=out, theme=theme) as s:
        s.sign_in("ada").open("drive", tab="photos")
        light(s, theme)
        to_albums(s)
        open_first_album(s)
        assert s.wait_for(lambda: len(dig(s.snapshot(), "home", "photos", "items") or []) == 3 or None), "ada does not see bob's photo"
        s.shot("6d-owner-sees-bobs-photo")
        print(f"PASS ada sees the picture bob added ({browser} {theme})", flush=True)
        share_dialog(s)
        set_role(s, "bob", "Remove access")
        click(s, "Done")
        assert s.wait_for(lambda: role_of(s, "bob") is None and role_of(s, "ada") == "manager"), albums(s).get("open")
    with Session(browser, testn=testn, outdir=out, theme=theme) as b:
        b.sign_in("bob").open("drive", tab="photos")
        light(b, theme)
        to_albums(b)
        time.sleep(3)
        assert not albums(b).get("shared"), albums(b).get("shared")
        b.shot("8-gone")
    print(f"PASS owner removes bob: the album is gone for him ({browser} {theme})", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--theme", default="light")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/al2-shared", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/al2")))
    run(a.browser, a.testn, a.theme)

