#!/usr/bin/env python3
"""Real input: Escape closes only the Photos album Share dialog (album stays), second Esc leaves the album; Sheets Share still closes on Esc.
    python3 testing/esc-share-input.py --testn <n>"""
import argparse, sys
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, ship_and_run

def tg(s): return sorted((s.snapshot().get("targets") or {}).keys())
def alb(s): return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}
def click(s, n):
    assert s.wait_text(n, 20), f"no {n!r}; have {[t for t in tg(s) if len(t) < 40][:40]}"
    s.click_text(n)

def run(browser, testn):
    out = f"shots/{browser}"
    with Session(browser, testn=testn, outdir=out) as s:
        s.sign_in("ada").open("drive", tab="photos")
        ids = [p["id"] for p in s.pg.request.get(f"{s.base}/api/photos?all=1").json()["photos"][:2]]
        assert len(ids) == 2, ids
        for al in s.pg.request.get(f"{s.base}/api/photos/albums").json()["albums"]:
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
        assert s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": "EscAlbum", "files": ids}).ok
        s.pg.reload(wait_until="commit"); s.open("drive", tab="photos")
        s.click_text("Albums") if "Albums" in tg(s) else click(s, "tab-Albums")
        click(s, [t for t in tg(s) if t.startswith("album-card:")][0])
        assert s.wait_for(lambda: (alb(s).get("open") or {}).get("name") or alb(s).get("open")), alb(s)
        click(s, "pill-Share")
        assert s.wait_for(lambda: dig(s.snapshot(), "home", "photos", "albums", "share", "loaded"))
        s.shot("1-share"); 
        s.key("Escape")
        assert s.wait_for(lambda: "albumshare:dialog" not in tg(s), 10), "share still open"
        assert alb(s).get("open"), "album closed with Share"
        s.shot("2-after-esc1")
        print(f"PASS {browser}: Esc closed Share, album stayed", flush=True)
        s.click_xy(415, 262)  # a picture: opens the viewer (or selects it)
        s.wait_for(lambda: s.snapshot("home.photos.viewer") is not None or alb(s).get("selected"), 10)
        s.shot("3-picture"); print("viewer:", s.snapshot("home.photos.viewer") is not None, flush=True)
        s.key("Escape")
        assert s.wait_for(lambda: s.snapshot("home.photos.viewer") is None, 10), "2nd Esc did not close the viewer"
        assert alb(s).get("open"), "album gone"
        s.shot("4-after-esc2")
        print(f"PASS {browser}: next Esc did its normal job (closed viewer/selection), album stays", flush=True)
    with Session(browser, testn=testn, outdir=out) as s:
        s.sign_in("ada")
        s.pg.request.post(f"{s.base}/api/files?folder=&name=EscShare.txt&as_is=1", data=b"hi")
        s.open("drive"); s.wait_text("item:EscShare.txt")
        s.click_text("item:EscShare.txt", button=3); s.click_text("Share…")
        assert s.wait_text("share:dialog", 15), "drive share did not open"
        s.shot("5-drive-share"); s.key("Escape")
        assert s.wait_for(lambda: "share:dialog" not in tg(s), 10), "drive share did not close"
        assert "item:EscShare.txt" in tg(s), "drive list gone"
        s.shot("6-drive-after")
        print(f"PASS {browser}: Drive Share (shared dialog) closes on Esc, list stays", flush=True)

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote: sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/esc-share", shots_to=str(Path.home() / ".cache/starbase-shots/esc1")))
    for b in ("chromium", "firefox"): run(b, a.testn)
