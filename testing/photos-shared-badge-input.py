#!/usr/bin/env python3
"""Real input for card 111: a shared album shows that it is shared, and with how many people.

The owner (claude, or ada on a server without that account) shares an album with bob (Viewer):
her Albums page says "2 pictures · shared with 1 person" and the cover has a people badge "1";
bob's Shared with me card has the badge "1" (the owner). Chromium + Firefox at 1280, one 640 shot.

    TESTN=n ~/.claude/tools/starsheets-testserver.sh up ; testing/seed.py --set dates
    python3 testing/photos-shared-badge-input.py --testn <n> [--browser chromium|firefox] [--narrow]
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, ship_and_run

ALBUM = "Badge trip"


def albums(s):
    return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}


def tg(s):
    return sorted((s.snapshot().get("targets") or {}).keys())


def to_albums(s, w):
    s.pg.set_viewport_size({"width": w, "height": 800})
    s.open("drive", tab="photos")
    s.click_text("Albums") if "Albums" in tg(s) else s.click_text("tab-Albums")


def sign(s):
    for u in ("claude", "ada"):
        try:
            s.sign_in(u)
            return u
        except Exception as e:  # noqa: BLE001 - the test server may not have claude
            print("sign-in", u, "failed:", str(e)[:80], flush=True)
    raise SystemExit("no owner account")


def run(browser, testn, w):
    out = f"shots/{browser}-{w}"
    with Session(browser, testn=testn, outdir=out) as s:
        owner = sign(s)
        s.open("drive", tab="photos")
        ids = [p["id"] for p in s.pg.request.get(f"{s.base}/api/photos?all=1").json()["photos"][:2]]
        assert len(ids) == 2, ids
        for al in s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"]:
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
        r = s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": ALBUM, "files": ids})
        assert r.ok, r.text()
        aid = s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"][0]["id"]
        r = s.pg.request.post(f"{s.base}/api/photos/albums/{aid}/members", data={"members": [["bob", "viewer"]]})
        assert r.ok, r.text()
        s.pg.reload(wait_until="commit")
        to_albums(s, w)
        assert s.wait_text(f"album-shared:{ALBUM}", 20), tg(s)[:40]
        card = next(c for c in albums(s)["albums"] if c["name"] == ALBUM)
        assert card["people"] == 1 and card["line"] == "2 pictures · shared with 1 person", card
        s._at(*s._locate(f"album-shared:{ALBUM}"))
        s.shot("owner-albums")
        print(f"PASS {owner} sees the badge and '{card['line']}' ({browser} {w})", flush=True)
    with Session(browser, testn=testn, outdir=out) as b:
        b.sign_in("bob")
        to_albums(b, w)
        assert b.wait_for(lambda: albums(b).get("shared")), "no Shared with me"
        c = next(c for c in albums(b)["shared"] if c["name"] == ALBUM)
        assert c["people"] == 1, c
        assert b.wait_text(f"album-shared:{ALBUM}", 20)
        b.shot("bob-shared-with-me")
        print(f"PASS bob sees the badge (1 other person) ({browser} {w})", flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", default="chromium")
    ap.add_argument("--narrow", action="store_true")
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/card111", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/card111")))
    run(a.browser, a.testn, 640 if a.narrow else 1280)
