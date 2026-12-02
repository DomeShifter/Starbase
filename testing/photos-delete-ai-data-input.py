#!/usr/bin/env python3
"""Settings > Photos "Delete all face data…" / "Delete all AI tags…" (card 147), real clicks.

Account menu (right-click avatar) > Settings > Photos. For faces, then tags:
  1. click the row button, the confirm opens; Cancel: the data is still there (counts unchanged);
  2. click it again; if the owner checkbox is there, tick "For everyone on this server"; Delete:
     snackbar "... deleted", People list / tag count empty, and (for everyone) the switch shows off.
Needs face and tag data on the server first (faces + tags models on, a seeded set scanned).
Counts are compared with a baseline read first; a baseline of 0 is a FAIL (nothing tested).
Run: testing/photos-delete-ai-data-input.py --testn N [--user ada]
"""
import argparse
import os
import sqlite3
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def seed_db(testn):
    """Faces, two named people, and AI tags for every indexed picture (the models cannot be downloaded
    on the test box). The server holds the index exclusively: stop its container, edit, start again."""
    name, db = f"sstest{testn}", f"/srv/build/testdata/sstest{testn}/cache/photos/index.sqlite"
    subprocess.run(["docker", "stop", "-t", "20", name], check=True, capture_output=True)
    con = sqlite3.connect(db, timeout=10)
    try:
        keys = [r[0] for r in con.execute("SELECT DISTINCT COALESCE(thumb, hash) FROM photos WHERE path LIKE 'ada/%'")]
        fmodel = "auraface"
        for tb in ("faces", "people", "person_names", "face_not", "ai_tags"):
            con.execute(f"DELETE FROM {tb}")
        con.execute("INSERT INTO settings(k, v) VALUES('faces','on') ON CONFLICT(k) DO UPDATE SET v='on'")
        con.execute("INSERT INTO settings(k, v) VALUES('ai_tags','on') ON CONFLICT(k) DO UPDATE SET v='on'")
        for i, k in enumerate(keys):
            con.execute("INSERT INTO people(name, created) VALUES('', 0)")
            pid = con.execute("SELECT last_insert_rowid()").fetchone()[0]
            con.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person) VALUES(?,?,?,?,?,?,?,?,?,?)",
                        (k, fmodel, 0.1 + i / 10, 0.1, 0.2, 0.2, 0.95, 80.0, b"\0" * 16, pid))
            con.execute("INSERT INTO person_names(person, user, name) VALUES(?,?,?)", (pid, "ada", f"Person {i}"))
            for w, sc in (("dog", 0.8), ("beach", 0.5)):
                con.execute("INSERT OR REPLACE INTO ai_tags(thumb, word, score, model) VALUES(?,?,?,?)", (k, w, sc, "siglip2-standard"))
        con.commit()
        return len(keys)
    finally:
        con.close()
        subprocess.run(["docker", "start", name], check=True, capture_output=True)
        time.sleep(3)


def scroll_to(s, tg, name, vh=800):
    """Wheel-scroll the Settings panel until the target is on screen (also the scroll smoke check)."""
    for _ in range(12):
        r = tg(name)
        if r and 60 < r[1] < vh - 60:
            return True
        s.pg.mouse.move(640, 400)
        s.pg.mouse.wheel(0, 250)
        time.sleep(0.5)
    return False


def check(browser, testn, user):
    n = seed_db(testn)
    print(f"{browser}: seeded faces+tags on {n} pictures")
    if n == 0:
        print("FAIL: no indexed pictures (run testing/seed.py --set shapes first)")
        return False
    with Session(browser, testn=testn) as s:
        s.sign_in(user)
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        forget = lambda: (s.snapshot("account.photosForget") or {})  # noqa: E731

        def people():
            v = call("GET", "api/photos/people", None)[1] or {}
            return len(v.get("people") or []) + int(v.get("groups_total") or len(v.get("groups") or []))

        def tags():
            p = (call("GET", "api/photos/tags", None)[1] or {}).get("progress") or {}
            return int(p.get("tags", p.get("n", 0)) or 0)

        info = lambda fid: call("GET", f"api/photos/info/{fid}", None)[1] or {}  # noqa: E731
        pics = (call("GET", "api/photos?all=1", None)[1] or {}).get("photos") or []
        fid = pics[0]["id"] if pics else None
        if fid:
            r = s.pg.evaluate("""async (id) => { const g = await (await fetch('api/photos/info/'+id)).json();
              const r = await fetch('api/photos/info/'+id, {method:'PUT', headers:{'Content-Type':'application/json','If-Match':g.etag},
                body: JSON.stringify(Object.assign({}, g.info, {labels:['harbour']}))}); return r.status; }""", fid)
            print(f"{browser} typed label saved: status {r}")
        ok = True
        kw0 = (info(fid).get("info") or {}).get("labels") if fid else None
        if kw0 != ["harbour"]:
            print(f"FAIL typed label not saved: {info(fid).get('info')}")
            ok = False
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        for kind, count, path in (("faces", people, "api/photos/faces"), ("tags", tags, "api/photos/tags")):
            row, conf = f"settings:photos:delete-{kind}", f"settings:photos:delete-{kind}-confirm"
            assert s.wait_for(lambda: tg(row), secs=10), f"{row} missing"
            assert scroll_to(s, tg, row), f"could not scroll {row} into view: {tg(row)}"
            before = count()
            print(f"{browser} {kind}: before={before}")
            if before == 0:
                print(f"FAIL {kind}: nothing to delete (seed + scan first)")
                ok = False
                continue
            s.click_text(row)
            if not s.wait_for(lambda: tg(f"{conf}:cancel") and (forget().get("ask") or {}).get("kind") == kind, secs=6):
                s.shot(f"{browser}-{kind}-noconfirm")
                raise AssertionError(f"no confirm: row={tg(row)} forget={forget()}")
            s.shot(f"{browser}-{kind}-confirm")
            s.click_text(f"{conf}:cancel")
            assert s.wait_for(lambda: not forget().get("ask"), secs=6), "Cancel did not close"
            after_cancel = count()
            ok &= after_cancel == before
            print(f"{browser} {kind}: after Cancel={after_cancel} (want {before})")
            s.click_text(row)
            assert s.wait_for(lambda: tg(f"{conf}:ok"), secs=6), "no confirm (2)"
            everyone = bool(tg(f"{conf}:everyone"))
            if everyone:
                s.click_text(f"{conf}:everyone")
                assert s.wait_for(lambda: (forget().get("ask") or {}).get("everyone") is True, secs=4), "checkbox did not tick"
            s.click_text(f"{conf}:ok")
            assert s.wait_for(lambda: forget().get("said"), secs=20), "no snackbar state"
            after = count()
            on = (call("GET", path, None)[1] or {}).get("on")
            print(f"{browser} {kind}: after Delete={after} everyone={everyone} on={on} said={forget().get('said')}")
            ok &= after == 0 and (not everyone or on is False)
            s.shot(f"{browser}-{kind}-deleted")
        kw1 = (info(fid).get("info") or {}).get("labels") if fid else None
        print(f"{browser} typed label after both deletes: {kw1}")
        ok &= kw1 == ["harbour"]
        # smoke: close Settings, click into the main content, type in search, wheel-scroll
        s.key("Escape")
        s.wait_for(lambda: not tg("appearance:now"), secs=6)
        s.pg.set_viewport_size({"width": 1280, "height": 300}); time.sleep(1)
        s.click_text("drive:search"); s.pg.keyboard.type("zz", delay=30); time.sleep(1.2)
        names = lambda: [f["name"] for f in ((s.snapshot().get("home") or {}).get("files") or [])]  # noqa: E731
        typed = len(names()) == 0
        print(f"{browser} smoke: typing in search filters (files after 'zz': {len(names())}) -> {typed}")
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(1)
        ok &= typed
        s.click_text("My files"); time.sleep(1.5)
        fl = lambda: (s.snapshot().get("home") or {}).get("files") or []  # noqa: E731
        if fl():
            y0 = fl()[0]["rect"][1]; s.pg.mouse.move(700, 200); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
            moved = fl()[0]["rect"][1] != y0 or len(fl()) < 5
            print(f"{browser} smoke: wheel scrolls main content (or list fits) -> {moved}")
            ok &= moved
        else:
            print(f"FAIL smoke: My files empty")
            ok = False
        return ok


def non_owner(browser, testn):
    """bob: no 'For everyone' box, and the routes answer 403 for everyone=true."""
    ok = True
    with Session(browser, testn=testn) as s:
        s.sign_in("bob")
        s.open("drive")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open (bob)"
        s.click_text("tab:Photos")
        for kind in ("faces", "tags"):
            row, conf = f"settings:photos:delete-{kind}", f"settings:photos:delete-{kind}-confirm"
            assert s.wait_for(lambda: tg(row), secs=10), f"{row} missing for bob"
            assert scroll_to(s, tg, row), f"could not scroll {row} into view"
            s.click_text(row)
            assert s.wait_for(lambda: tg(f"{conf}:ok"), secs=6), "no confirm (bob)"
            has = bool(tg(f"{conf}:everyone"))
            s.shot(f"{browser}-bob-{kind}-confirm")
            s.click_text(f"{conf}:cancel")
            time.sleep(0.8)
            code = s.pg.evaluate("""async (k) => (await fetch('api/photos/'+k+'/delete', {method:'POST',
              headers:{'Content-Type':'application/json'}, body: JSON.stringify({everyone:true})})).status""", kind)
            print(f"{browser} bob {kind}: everyone box shown={has} (want False), everyone=true -> HTTP {code} (want 403)")
            ok &= (not has) and code == 403
    return ok


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--user", default="ada")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-delete-ai-data"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-delete-ai", env="set -o pipefail &&", shots_to=shots))
    ok = [r for b in ("chromium", "firefox") for r in (check(b, args.testn, args.user), non_owner(b, args.testn))]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
