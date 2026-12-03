#!/usr/bin/env python3
# Last updated: 2026-12-03T21:00:00Z
"""Card 225: Photos Info chips (AI suggestions + Tags you added) never wrap inside the chip at the narrow panel width.
Run like photos_ai_tags_input.py (--db, --browser chromium|firefox). Seeds 5 AI words (long, 3-letter, short) + 3 own tags,
measures from the test targets: tick and cross of one chip share one top (same line), every chip has the same height, shot per browser.
One-off: delete at merge."""
import http.cookiejar, json, os, sqlite3, subprocess, sys, time, urllib.parse, urllib.request, base64
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pai", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/f225")))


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
        for w, sc in (("interchangeable", 0.9), ("sea", 0.8), ("boat", 0.7), ("skyline", 0.6), ("photography", 0.5)):
            con.execute("INSERT OR REPLACE INTO ai_tags(thumb, word, score, model) VALUES(?, ?, ?, ?)", (key[0], w, sc, model))
        return key
    key = edit_db(db, cont, base, seed)
    rec("picture indexed (thumb key found)", bool(key and key[0]), key)
    rec("API lists the seeded tags", [t["word"] for t in api.call("GET", f"api/photos/tags/{fid}").get("tags", [])] == ["interchangeable", "sea", "boat", "skyline", "photography"], "")

    def session(u, p):
        S = ui.Session(br, base=base); S.sign_in(u, p)
        return S
    S = session(user, pw)
    S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:photos", on=True); time.sleep(3)
    S.hook("home:photos:tab", tab="photos"); time.sleep(2); S.hook("home:photos:open", index=0); time.sleep(3)
    if not (S.snapshot("home.photos.viewer") or {}).get("info"): S.click_text("viewer:info"); time.sleep(3)
    S.click_text("viewer:info:add-tag"); time.sleep(1); S.pg.keyboard.type("harbour, lighthouse, sunsets over the bay"); time.sleep(0.5); S.key("Return"); time.sleep(2)
    S.pg.mouse.move(1100, 500); S.pg.mouse.wheel(0, 3000); time.sleep(1.5)
    t = S.snapshot("targets") or {}
    print("TARGETSAMPLE", [(k, t[k]) for k in t if "ai-keep:0" in k], flush=True)
    keep = sorted((k, v) for k, v in t.items() if k.startswith("viewer:info:ai-keep:"))
    rem = {k.rsplit(":", 1)[1]: v for k, v in t.items() if k.startswith("viewer:info:ai-remove:")}
    rec("5 AI chips have targets", len(keep) == 5 and len(rem) == 5, [k for k, _ in keep])
    def rc(v):  # rect -> (x, y, w, h)
        if isinstance(v, dict): v = [v.get("x"), v.get("y"), v.get("w", 0), v.get("h", 0)]
        return tuple(list(v) + [0, 0])[:4]  # [cx, cy] centre or [x, y, w, h]
    ys = []
    for k, v in keep:
        n = k.rsplit(":", 1)[1]; a, b = rc(v), rc(rem[n]); ys.append(a[1])
        rec(f"chip {n}: tick and cross on one line", abs(a[1] - b[1]) < 1.0 and a[3] == b[3], (a, b))
    rows = sorted(set(round(y) for y in ys))
    pitch = [rows[i + 1] - rows[i] for i in range(len(rows) - 1)]
    rec(f"row pitch equal (all chips single-line height; rows {rows})", len(rows) >= 2 and max(pitch) - min(pitch) <= 1, pitch)
    print("CHIPMEASURE", json.dumps({"browser": br, "ai_tops": ys, "pitch": pitch, "info_rows": (S.snapshot("home.photos.viewer") or {}).get("info_rows")})[:600], flush=True)
    S.shot(f"{br}-chips"); S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
