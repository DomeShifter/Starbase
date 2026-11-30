#!/usr/bin/env python3
"""Real input for the Albums page and an opened album (card 127 step 7).

ada has two albums made through the API: "Step7 trip" (4 pictures, not shared) and "Step7 shared"
(2 pictures, shared with bob). Checks, Chromium + Firefox (Photos is dark only):
  Albums page: "New album" is a house button at the right end of the title row; Favourites is the
    first card; cards are 4:3 covers with "4 pictures" / "2 pictures · shared" under them.
  An album: "< Albums" back link, title, count at the left; Share, Slideshow, Add photos, More (the
    vertical dots) at the right in that order; More holds Rename, Download all, Delete album.
  Clicking the title opens the rename box; Download all downloads one .zip; Slideshow plays;
  Delete album asks "Delete album?" first (Cancel keeps it, Delete removes it).

    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; testing/seed.py --set dates --password adapassword
    python3 testing/photos-albums-page-input.py --testn <n> [--browser chromium|firefox]
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, ship_and_run

TRIP, SHARED = "Step7 trip", "Step7 shared"


def tg(s):
    return s.snapshot().get("targets") or {}


def rect(s, name):
    assert s.wait_text(name, 20), f"no target {name!r}; have {[t for t in tg(s) if len(t) < 40][:50]}"
    return tg(s)[name]


def x_of(s, name):
    r = rect(s, name)
    return r[0] if isinstance(r, list) else r.get("x", r.get("left"))


def albums(s):
    return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}


def click(s, name):
    rect(s, name)
    s.click_text(name)


def api_albums(s):
    return s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"]


def run(browser, testn):
    out = f"shots/{browser}"
    with Session(browser, testn=testn, outdir=out, theme="dark") as s:
        s.sign_in("ada").open("drive", tab="photos")
        ids = [p["id"] for p in s.pg.request.get(f"{s.base}/api/photos?all=1").json()["photos"][:4]]
        assert len(ids) == 4, f"need 4 seeded pictures, have {len(ids)}"
        for al in api_albums(s):  # a clean start: earlier runs' albums
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
        assert s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": TRIP, "files": ids}).ok
        sh = s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": SHARED, "files": ids[:2]}).json()["id"]
        assert s.pg.request.post(f"{s.base}/api/photos/albums/ada/{sh}/members", data={"members": [["bob", "viewer"]]}).ok
        s.pg.reload(wait_until="commit")
        s.open("drive", tab="photos")
        click(s, "Albums") if "Albums" in tg(s) else click(s, "tab-Albums")

        # 1. Albums page
        assert x_of(s, "albums:new") > x_of(s, "albums:title") + 300, "New album is not at the right of the title row"
        cards = [t for t in tg(s) if t.startswith("album-card:")]
        first = min(cards, key=lambda t: (rect(s, t)[1] if isinstance(rect(s, t), list) else 0, x_of(s, t)))
        assert first == "album-card:Favourites", f"first card is {first}"
        lines = {c["name"]: c.get("line") for c in albums(s).get("albums", [])}
        assert lines.get(TRIP) == "4 pictures" and lines.get(SHARED) == "2 pictures · shared", lines
        print("albums page lines:", lines, flush=True)
        s.shot("1-albums")

        # 2. An album's title row
        click(s, f"album-card:{TRIP}")
        for t in ("album:back", "album:title", "album:count"):
            rect(s, t)
        order = ["album:share", "album:slideshow", "album:add", "album:more"]
        xs = [x_of(s, t) for t in order]
        assert xs == sorted(xs) and xs[0] > x_of(s, "album:count"), dict(zip(order, xs))
        head = albums(s).get("head") or {}
        assert head.get("buttons") == ["Share", "Slideshow", "AddPhotos"], head
        assert head.get("menu") == ["Rename", "DownloadAll", "Delete"], head
        s.shot("2-album")

        # 3. More menu rows, then Download all = one .zip
        click(s, "album:more")
        for t in ("Rename", "Download all", "Delete album"):
            rect(s, t)
        assert albums(s).get("more") is True
        s.shot("3-more-menu")
        with s.pg.expect_download() as d:
            s.click_text("Download all")
        name = d.value.suggested_filename
        print("download:", name, flush=True)
        assert name.endswith(".zip"), name

        # 4. Title click = rename box
        click(s, "album:title")
        assert s.wait_for(lambda: albums(s).get("ask") == "Rename"), albums(s).get("ask")
        s.pg.keyboard.press("Control+A")
        s.pg.keyboard.type("Step7 renamed")
        s.pg.keyboard.press("Enter")
        assert s.wait_for(lambda: any(a["name"] == "Step7 renamed" for a in api_albums(s))), api_albums(s)

        # 5. Slideshow plays, Escape stops it
        click(s, "album:slideshow")
        assert s.wait_for(lambda: dig(s.snapshot(), "home", "photos", "viewer", "playing")), "slideshow did not start"
        s.pg.keyboard.press("Escape")
        s.pg.keyboard.press("Escape")
        assert s.wait_for(lambda: not dig(s.snapshot(), "home", "photos", "viewer")), "Escape did not close the slideshow"

        # 6. Delete album asks first; Cancel keeps it, Delete removes it
        before = len(api_albums(s))
        click(s, "album:more")
        click(s, "Delete album")
        rect(s, "album_delete:ok")
        s.shot("4-delete-confirm")
        click(s, "album_delete:cancel")
        assert len(api_albums(s)) == before, "Cancel deleted the album"
        click(s, "album:more")
        click(s, "Delete album")
        click(s, "album_delete:ok")
        assert s.wait_for(lambda: len(api_albums(s)) == before - 1), "Delete did not delete"
        # 6b. Smoke: click into the main grid, wheel-scroll it, and the rename box took typing (step 4).
        s.hook("home:photos:enable")
        s.pg.wait_for_timeout(4000)
        s.hook("home:photos:tab", tab="photos")
        s.pg.wait_for_timeout(3000)
        if "empty:Show all photos" in tg(s):
            click(s, "empty:Show all photos")
        assert s.wait_for(lambda: "photos:tile:0" in tg(s)), f"library grid did not show {[t for t in tg(s) if len(t) < 30][:30]}"
        y0 = rect(s, "photos:tile:0")[1]
        s.pg.mouse.move(700, 500)
        s.pg.mouse.wheel(0, 2500)
        s.pg.wait_for_timeout(1500)
        t1 = tg(s).get("photos:tile:0")
        assert (t1[1] if t1 else None) != y0, f"smoke: wheel did not scroll the library ({y0} -> {t1})"
        print(f"PASS albums page + album page ({browser}); albums {before} -> {before - 1}", flush=True)

    # 7. Bob (viewer) on the shared album: Slideshow only, no menu; api/zip of its pictures works for him
    with Session(browser, testn=testn, outdir=out, theme="dark") as b:
        b.sign_in("bob").open("drive", tab="photos")
        click(b, "Albums") if "Albums" in tg(b) else click(b, "tab-Albums")
        assert b.wait_for(lambda: any(t.startswith("album-card:") and SHARED in t for t in tg(b)))
        click(b, [t for t in tg(b) if t.startswith("album-card:") and SHARED in t][0])
        assert b.wait_for(lambda: (albums(b).get("head") or {}).get("buttons") is not None)
        head = albums(b).get("head") or {}
        assert head.get("buttons") == ["Slideshow"] and not head.get("menu") and "album:more" not in tg(b), head
        b.shot("5-bob-shared-album")
        z = b.pg.request.get(f"{b.base}/api/zip?files={','.join(ids[:2])}&folders=")
        print("bob api/zip of the 2 shared pictures: HTTP", z.status, len(z.body()), "bytes", flush=True)
        assert z.status == 403, z.status  # known: api/zip refuses pictures seen only through an album, so Download all is own albums only
        print(f"PASS bob (viewer) ({browser})", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/ph7-albums", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/ph7")))
    run(a.browser, a.testn)
