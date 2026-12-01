#!/usr/bin/env python3
# Last updated: 2026-11-29T21:16:13Z
"""Real-input check of the AI tags row in the Photos viewer's Info panel (card 31, step 6).
Run:  photos_ai_tags_input.py http://<host>:<port> --browser chromium|firefox --db <test server's photos index.sqlite> [--container sstestN]
      [--user ada --password adapassword] [--viewer bob --viewer-password bobspassword]
The --db path is on the build box (the run happens there): cache/photos/index.sqlite of the test server. The server holds\nthat file with an exclusive lock, so the script stops the test server's docker container while it edits (name sstest<N> from the port).
Steps: ada uploads one picture (as_is=1) into a new folder, shares the folder with the viewer (view only), turns
AI tags on and seeds three AI tags (boat 0.8, sky 0.6, beach 0.4) straight into the index (no model download).
Then, in the browser:
 1. ada opens the picture, Info: "Tags" and "AI tags" rows; info_rows has ("AI tags", "boat, sky, beach");
    targets viewer:info:ai-tags, viewer:info:ai-keep:N and viewer:info:ai-remove:N exist.
 2. Click viewer:info:ai-remove:1 (sky) -> after a reload AI tags = "boat, beach" (and the API agrees).
 3. Click viewer:info:ai-keep:0 (boat) -> after a reload Tags = "boat", AI tags = "beach".
 3b. Typing "boat, harbour" into the Tags row saves (still there after a reload).
 4. The viewer opens the same picture: the AI tags row shows, but no ai-keep / ai-remove targets.
 5. AI tags turned off (index setting) -> after a reload there is no AI tags row (no empty placeholder).
Screenshots: <browser>-ai-tags-owner / -viewer (dark: Photos is dark only)."""
import http.cookiejar, json, os, sqlite3, subprocess, sys, time, urllib.parse, urllib.request, base64
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pai", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/ai")))


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"; self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": pw})
    def call(self, m, path, body=None, raw=False):
        data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None: rq.add_header("Content-Type", "application/octet-stream" if isinstance(body, bytes) else "application/json")
        with self.op.open(rq, timeout=60) as r: b = r.read()
        return b if raw else (json.loads(b) if b else {})


def edit_db(db, container, base, fn):
    """The server holds the index with locking_mode=EXCLUSIVE: stop its container, edit, start it again (CT105 run)."""
    subprocess.run(["docker", "stop", "-t", "20", container], check=True, capture_output=True)
    con = sqlite3.connect(db, timeout=10)
    try: out = fn(con); con.commit()
    finally: con.close()
    subprocess.run(["docker", "start", container], check=True, capture_output=True)
    for _ in range(60):
        try: urllib.request.urlopen(base, timeout=3).read(10); break
        except Exception: time.sleep(1)
    return out


def arg(a, k, d): return a[a.index(k) + 1] if k in a else d


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = arg(a, "--browser", "chromium"); db = arg(a, "--db", "")
    user, pw = arg(a, "--user", "ada"), arg(a, "--password", "adapassword")
    vu, vpw = arg(a, "--viewer", "bob"), arg(a, "--viewer-password", "bobspassword")
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    if not db or not os.path.exists(db): print("FAIL --db must name the test server's index.sqlite", flush=True); sys.exit(2)
    cont = arg(a, "--container", "sstest" + base.rstrip("/").rsplit(":", 1)[1][2:]); api = Api(base, user, pw); folder = f"ai-{br}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    fid = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": "boat.jpg", "as_is": 1}), BASE_JPEG)["id"]
    api.call("POST", f"api/folders/sharing?path={urllib.parse.quote(folder, safe='')}", {"people": {vu: "view"}})
    api.call("POST", "api/photos/enable?" + urllib.parse.urlencode({"folder": folder}))
    for _ in range(60):
        rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
        if rows and all(p["state"] != "pending" for p in rows): break
        time.sleep(1)
    def seed(con):
        key = con.execute("SELECT COALESCE(thumb, hash) FROM photos WHERE path LIKE ? ORDER BY rowid DESC LIMIT 1", (f"%{folder}/boat.jpg",)).fetchone()
        if not (key and key[0]): return key
        model = (con.execute("SELECT v FROM settings WHERE k='ai_tags_model'").fetchone() or ["standard"])[0]
        model = "siglip2-light" if model == "light" else "siglip2-standard"
        con.execute("INSERT INTO settings(k, v) VALUES('ai_tags', 'on') ON CONFLICT(k) DO UPDATE SET v = excluded.v")
        for w, sc in (("boat", 0.8), ("sky", 0.6), ("beach", 0.4)):
            con.execute("INSERT OR REPLACE INTO ai_tags(thumb, word, score, model) VALUES(?, ?, ?, ?)", (key[0], w, sc, model))
        return key
    key = edit_db(db, cont, base, seed)
    rec("picture indexed (thumb key found)", bool(key and key[0]), key)
    rec("API lists the seeded tags", [t["word"] for t in api.call("GET", f"api/photos/tags/{fid}").get("tags", [])] == ["boat", "sky", "beach"], "")

    def session(u, p):
        S = ui.Session(br, base=base); S.sign_in(u, p)
        return S
    def open_pic(S):
        S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:photos", on=True); time.sleep(3)
        S.hook("home:photos:tab", tab="photos"); time.sleep(2); S.hook("home:photos:open", index=0); time.sleep(3)
        if not (S.snapshot("home.photos.viewer") or {}).get("info"): S.click_text("viewer:info"); time.sleep(3)
        S.pg.mouse.move(1100, 500); S.pg.mouse.wheel(0, 3000); time.sleep(1.5)
    rows = lambda S: {r[0]: r[1] for r in (S.snapshot("home.photos.viewer") or {}).get("info_rows") or []}
    tg = lambda S: S.snapshot("targets") or {}

    S = session(user, pw); open_pic(S); r = rows(S); t = tg(S)
    rec("owner: AI tags row with all three, best first", r.get("AI tags") == "boat, sky, beach", r)
    rec("owner: Keep and Remove buttons", all(k in t for k in ("viewer:info:ai-tags", "viewer:info:ai-keep:0", "viewer:info:ai-remove:1")), [k for k in t if "ai-" in k])
    S.shot(f"{br}-ai-tags-owner")
    S.click_text("viewer:info:ai-remove:1"); time.sleep(2)
    S.pg.reload(); time.sleep(6); open_pic(S); r = rows(S)
    rec("remove: sky gone after reload", r.get("AI tags") == "boat, beach", r)
    rec("remove: gone in the API too", [x["word"] for x in api.call("GET", f"api/photos/tags/{fid}").get("tags", [])] == ["boat", "beach"], "")
    S.click_text("viewer:info:ai-keep:0"); time.sleep(2)
    S.pg.reload(); time.sleep(6); open_pic(S); r = rows(S)
    rec("keep: boat moved to Tags after reload", r.get("Tags") == "boat" and r.get("AI tags") == "beach", r)
    S.click_text("viewer:info:edit:labels"); time.sleep(1); S.pg.keyboard.type("boat, harbour"); time.sleep(0.5); S.key("Return"); time.sleep(2)
    S.pg.reload(); time.sleep(6); open_pic(S); r = rows(S)
    rec("Tags row (renamed from Labels) still edits and saves", r.get("Tags") == "boat, harbour" and r.get("AI tags") == "beach", r)
    S.close()

    V = session(vu, vpw); open_pic(V); r = rows(V); t = tg(V)
    rec("viewer: AI tags shown read-only", r.get("AI tags") == "beach" and not any(k.startswith(("viewer:info:ai-keep", "viewer:info:ai-remove")) for k in t), [k for k in t if "ai-" in k])
    V.shot(f"{br}-ai-tags-viewer"); V.close()

    edit_db(db, cont, base, lambda c: c.execute("UPDATE settings SET v = 'off' WHERE k = 'ai_tags'"))
    api = Api(base, user, pw)
    S = session(user, pw); open_pic(S); r = rows(S)
    rec("off: no AI tags row", "AI tags" not in r and "viewer:info:ai-tags" not in tg(S), r)
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
