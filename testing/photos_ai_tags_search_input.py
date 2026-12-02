#!/usr/bin/env python3
# Last updated: 2026-12-02T15:32:17Z
"""Real-input check of Photos search over own labels and AI tags (card 31, step 7).
Run like photos_ai_tags_input.py:  photos_ai_tags_search_input.py http://<host>:<port> --browser chromium|firefox --db <index.sqlite> [--container sstestN]
Steps: ada uploads p1.jpg (AI tag "kayak" seeded in the index, AI tags on) and p2.jpg (own label "kayak trip" via PUT api/photos/info).
 1. Photo Mode, click target photo-search, type "kaya": snapshot home.photos.searchHits holds p1.jpg and p2.jpg.
    Since card 181 (mockup F5) hits come in date order under day headings, not best match first, and a search
    looks through the whole library: so file names carry a per-run prefix, hits are narrowed to that prefix
    and compared as a set (order is no longer checked).
 2. Remove p1's AI tag (POST api/photos/tags/ID/remove {"word":"kayak"}), reload, search "kayak": hits == ["p2.jpg"].
 3. Re-seed the tag, turn AI tags off (index setting ai_tags=off), reload, search "kayak": hits == ["p2.jpg"].
Screenshot <browser>-ai-search (Photos is dark only)."""
import os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import photos_ai_tags_input as K  # Api, edit_db, BASE_JPEG, arg, ui
ui = K.ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pais", pyname="p.py",
                             extra={"photos_ai_tags_input.py": open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "photos_ai_tags_input.py"), "rb").read()},
                             shots_to=os.path.expanduser("~/.cache/starbase-shots/ai7")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = K.arg(a, "--browser", "chromium"); db = K.arg(a, "--db", "")
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    if not db or not os.path.exists(db): print("FAIL --db must name the index.sqlite", flush=True); sys.exit(2)
    cont = K.arg(a, "--container", "sstest" + base.rstrip("/").rsplit(":", 1)[1][2:]); api = K.Api(base, "ada", "adapassword")
    folder = f"srch-{br}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    ids = {}
    run = folder.rsplit("/", 1)[-1] + "-"
    for n in ("p1.jpg", "p2.jpg"):
        ids[n] = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": run + n, "as_is": 1}), K.BASE_JPEG + (run + n).encode())["id"]
    api.call("POST", "api/photos/enable?" + urllib.parse.urlencode({"folder": folder}))
    for _ in range(60):
        rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
        if len(rows) >= 2 and all(p["state"] != "pending" for p in rows): break
        time.sleep(1)
    inf = api.call("GET", f"api/photos/info/{ids['p2.jpg']}")
    rq = urllib.request.Request(api.base + f"api/photos/info/{ids['p2.jpg']}", method="PUT", data=b'{"labels":["kayak trip"]}')
    rq.add_header("Content-Type", "application/json"); rq.add_header("If-Match", inf.get("etag", "none")); api.op.open(rq, timeout=30).read()
    def seed(con):
        key = con.execute("SELECT COALESCE(thumb, hash) FROM photos WHERE path LIKE ? ORDER BY rowid DESC LIMIT 1", (f"%{folder}/{run}p1.jpg",)).fetchone()
        if not (key and key[0]): return key
        model = (con.execute("SELECT v FROM settings WHERE k='ai_tags_model'").fetchone() or ["standard"])[0]
        model = "siglip2-light" if model == "light" else "siglip2-standard"
        con.execute("INSERT INTO settings(k, v) VALUES('ai_tags', 'on') ON CONFLICT(k) DO UPDATE SET v = excluded.v")
        con.execute("INSERT OR REPLACE INTO ai_tags(thumb, word, score, model) VALUES(?, ?, ?, ?)", (key[0], "kayak", 0.8, model))
        return key
    key = K.edit_db(db, cont, base, seed)
    rec("p1 indexed, AI tag seeded", bool(key and key[0]), key)

    S = ui.Session(br, base=base); S.sign_in("ada", "adapassword")
    def hits(word):
        S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:photos", on=True); time.sleep(3)
        S.click_text("photo-search"); time.sleep(0.5); S.pg.keyboard.type(word); time.sleep(1.5)
        raw = (S.snapshot("home.photos") or {}).get("searchHits")
        if raw is None: return None  # missing data fails below, never a silent pass
        return sorted(h[len(run):] for h in raw if h.startswith(run))
    h = hits("kaya"); rec("prefix 'kaya': own label and AI tag both found", h == ["p1.jpg", "p2.jpg"], h)
    S.shot(f"{br}-ai-search")
    h = hits("kayak"); rec("'kayak' finds both", h == ["p1.jpg", "p2.jpg"], h)
    h = hits("zzzq"); rec("unknown word finds nothing", h == [], h)
    api.call("POST", f"api/photos/tags/{ids['p1.jpg']}/remove", {"word": "kayak"})
    S.pg.reload(); time.sleep(6)
    h = hits("kayak"); rec("removed AI tag: only the own label", h == ["p2.jpg"], h)
    K.edit_db(db, cont, base, lambda c: (c.execute("INSERT OR REPLACE INTO ai_tags(thumb, word, score, model) VALUES(?, 'kayak', 0.8, ?)", (key[0], "siglip2-standard")), c.execute("UPDATE settings SET v='on' WHERE k='ai_tags'")))
    S.pg.reload(); time.sleep(6)
    h = hits("kayak"); rec("re-seeded tag found again (AI tags on)", h == ["p1.jpg", "p2.jpg"], h)
    K.edit_db(db, cont, base, lambda c: c.execute("UPDATE settings SET v='off' WHERE k='ai_tags'"))
    S.pg.reload(); time.sleep(6)
    h = hits("kayak"); rec("AI tags off, after reload: only the own label", h == ["p2.jpg"], h)
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
