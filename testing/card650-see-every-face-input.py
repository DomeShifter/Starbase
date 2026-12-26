#!/usr/bin/env python3
"""Card 650, real mouse and keys: "Is this Sam?" about 70 faces shows them all before any is added.
Drawn faces only, written straight into the photo index of the own test server (it is stopped for that, and again
each time the index is read: the server keeps it locked). The index is compared row by row:
 1. The card has "Look at all 70", No and Skip, and no Yes. The window shows 1-60 of 70, the least alike first.
 2. The main button does nothing before the last row was on screen. Three faces unticked (one beside its whole
    photo), saved, undone: every face row and "not Sam" row is exactly as before.
 3. Again, saved with two quick clicks: 57 faces are Sam's, 3 are not Sam, and no other face changed hands; the
    second click, and a third as soon as the next pictures are there, do not answer the next batch. A lone face that looks like Sam only through the new ones is
    offered, not added (that also proves the faces were compared again).
 4. The last ten: No on the card and its Undo; then "Untick all", "None of these is Sam", and Undo at the bottom:
    those ten are as before.
 5. Both batches in one sitting: two faces unticked in the second, its Add gets no answer (the request is stopped in
    the browser), Undo of the first (the server's own answer) frees the ticks, the first is added again, and the second
    still has its two unticked. Exactly the ticked faces are Sam's, exactly the others are "not Sam". Undone, all is as before.
Run: SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card650-see-every-face-input.py
Exit 1 on any FAIL, 3 (INVALID) when the test itself is broken."""
import io, json, os, sqlite3, struct, subprocess, sys, time
from starbase_browser import session, _login

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N = os.environ.get("SBK_TESTN") or os.environ.get("TESTN") or str(int((os.environ.get("SBK_BASE") or ":3100").rstrip("/").rsplit(":", 1)[1]) - 3100)
KNOWN, ASKED, BATCH = 6, 70, 60
FAILS = []


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)
def rec(what, ok, more=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(more)[:300], flush=True)
    if not ok: FAILS.append(what)
def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(0.15)
    return None


def picture(i):
    from PIL import Image, ImageDraw
    im = Image.new("RGB", (480, 320), (60 + 37 * i % 160, 90 + 23 * i % 130, 110 + 51 * i % 120)); d = ImageDraw.Draw(im)
    skin = [(240, 205, 175), (224, 172, 135), (190, 135, 95), (140, 92, 62)][i % 4]
    hair = [(60, 40, 30), (150, 105, 55), (30, 30, 32), (112, 50, 28), (120, 120, 120)][i % 5]
    d.ellipse((150, 25, 330, 235), fill=hair); d.ellipse((165, 70, 315, 265), fill=skin)
    d.ellipse((205, 145, 217, 160), fill=(30, 25, 25)); d.ellipse((263, 145, 275, 160), fill=(30, 25, 25))
    d.ellipse((215, 205, 265, 218 + i % 5), fill=(150, 70, 70)); d.text((8, 8), str(i), fill=(255, 255, 255))
    b = io.BytesIO(); im.save(b, "JPEG", quality=88); return b.getvalue()


def emb(a, b, k, c):  # along Sam, along the group, in a direction of its own
    v = [0.0] * 512; v[0], v[1], v[2 + k] = a, b, c
    n = sum(x * x for x in v) ** 0.5
    return struct.pack("<512f", *(x / n for x in v))


class Index:
    """The index of the stopped server; started again afterwards."""
    def __enter__(self):
        subprocess.run(["docker", "stop", "-t", "20", f"sstest{N}"], check=True, capture_output=True)
        self.c = sqlite3.connect(f"/srv/build/testdata/sstest{N}/cache/photos/index.sqlite", timeout=10); return self.c
    def __exit__(self, *e):
        self.c.commit(); self.c.close()
        subprocess.run(["docker", "start", f"sstest{N}"], check=True, capture_output=True)


def rows():
    with Index() as c:
        f = {r[0]: r[1:] for r in c.execute("SELECT id, person, auto, grp, suggest, hidden FROM faces")}
        return f, set(c.execute("SELECT face, person FROM face_not"))


if not N: invalid("no test server number (SBK_TESTN)")
with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base = s.page, s.base; api = p.context.request
    p.set_viewport_size({"width": 1280, "height": 800})
    fol = api.post(f"{base}/api/folders?name=Faces").json()["path"]
    total = KNOWN + ASKED + 1
    for i in range(total):
        r = api.post(f"{base}/api/files?folder={fol}&name=face{i:02}.jpg&as_is=1", data=picture(i), headers={"content-type": "image/jpeg"})
        if not r.ok: invalid(f"upload {r.status} {r.text()[:120]}")
    r = api.post(f"{base}/api/photos/enable?folder={s.user}")
    if not r.ok: invalid(f"photos on: {r.status} {r.text()[:120]}")
    if not wait(lambda: sum(x.get("state") == "ready" for x in api.get(f"{base}/api/photos?all=1").json().get("photos") or []) >= total, 180): invalid("pictures never ready")
    with Index() as c:
        th = [r[0] for r in c.execute("SELECT COALESCE(thumb, hash) FROM photos WHERE path LIKE ? ORDER BY path", (f"{fol}/face%",))]
        if len(th) != total: invalid(f"{len(th)} of {total} pictures in the index for {fol}")
        for t in ("faces", "people", "person_names", "face_not", "merges"): c.execute(f"DELETE FROM {t}")
        c.execute("INSERT INTO settings(k, v) VALUES('faces', 'on') ON CONFLICT(k) DO UPDATE SET v = 'on'")
        sam = c.execute("INSERT INTO people(name, created) VALUES('', 0)").lastrowid
        c.execute("INSERT INTO person_names(person, user, name) VALUES(?, ?, 'Sam')", (sam, s.user))
        ids = []
        for i, t in enumerate(th):
            e = emb(1, 0, i, 0.1) if i < KNOWN else emb(0.5, 0.866, i, 0.2) if i < KNOWN + ASKED else emb(0.1, 0.65, i, 0.85)
            f = c.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, hash) VALUES(?, 'auraface', 0.34, 0.2, 0.33, 0.62, 0.95, 120, ?, ?, ?)",
                          (t, e, sam if i < KNOWN else None, t)).lastrowid
            c.execute("INSERT OR IGNORE INTO faces_done(thumb, model, detect) VALUES(?, 'auraface', 99)", (t,)); ids.append(f)
        known, asked, lone = ids[:KNOWN], ids[KNOWN:-1], ids[-1]
        c.execute(f"UPDATE faces SET suggest = ?, grp = ? WHERE id IN ({','.join('?' * ASKED)})", (sam, asked[0], *asked))

    def up():
        def ok():
            try: return api.get(f"{base}/api/photos?all=1").status < 500
            except Exception: return False
        if not wait(ok, 60): invalid("the server did not come back")
        if api.get(f"{base}/api/photos?all=1").status == 401: invalid("signed out by the restart")
        p.goto(base + "/?app=photos&test", wait_until="commit"); p.wait_for_function("window.starsheets", timeout=180000)
        call("run('home:photos',{\"on\":true})"); time.sleep(1); call("run('home:photos:tab',{\"tab\":\"people\"})")
    def call(e): return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.{e})"))
    def state(): return call("state()").get("ok") or {}
    def ppl(): return state().get("home", {}).get("photos", {}).get("people", {}) or {}
    def sheet(): return ppl().get("sheet") or {}
    def tg(): return state().get("targets") or {}
    def click(name, secs=10, twice=False):
        r = wait(lambda: tg().get(name), secs)
        if not r: s.shot(f"{B}-missing"); raise AssertionError(f"no {name} on screen; {sorted(k for k in tg() if k.startswith('people:'))[:12]}")
        p.mouse.click(r[0], r[1])
        if twice: p.mouse.click(r[0], r[1])
        time.sleep(0.4)
    def awake(place=0, which=1):  # a card's Yes [0] and No [1] sleep for a second when the card comes to its place
        return wait(lambda: (ppl().get("same") or [{}] * (place + 1))[place].get("awake", [0, 0])[which], 20)
    def open_window():
        up(); click("people:same-look", 40)
        if not wait(lambda: sheet().get("batch"), 20): raise AssertionError(f"the window has no faces: {sheet()}")
    def through():
        for _ in range(60):
            v = sheet()
            if v and v["shown"] == len(v["batch"]): return True
            p.mouse.move(600, 480); p.mouse.wheel(0, 200); time.sleep(0.35)
        return False
    def to_top():
        for _ in range(12): p.mouse.move(600, 480); p.mouse.wheel(0, -400); time.sleep(0.05)
        time.sleep(0.4)

    try:
        f0, n0 = rows()
        up()
        wait(lambda: any(k.startswith("people:same-card") for k in tg()), 40)
        t = tg(); s.shot(f"{B}-card")
        rec("the card has Look at all, No and Skip, and no Yes", all(f"people:same-{w}" in t for w in ("look", "no", "skip")) and "people:same-yes" not in t, sorted(k for k in t if "same" in k))
        click("people:same-look")
        wait(lambda: sheet().get("batch"), 20); v = sheet()
        rec("the window has all 70, the first 60 on screen", (v.get("faces"), len(v.get("batch") or [])) == (ASKED, BATCH), v)
        first = v["batch"]
        time.sleep(1.5); early = sheet()["shown"]
        click("people:sheet-go"); time.sleep(1)
        v = sheet()
        rec("the button waits for the last row", early < BATCH and v["start"] == 0 and not v["last"] and not v["busy"], (early, v))
        click("people:sheet-face:1"); click("people:sheet-photo:2")
        rec("the magnifier shows the whole photo, the big face and Sam's faces", sheet().get("photo") == first[2] and all(f"people:sheet-{k}" in tg() for k in ("whole", "big", "known")), sheet().get("photo")); s.shot(f"{B}-photo")
        click("people:sheet-flip"); click("people:sheet-back"); click("people:sheet-face:4")
        rec("three faces unticked", sheet()["off"] == 3, sheet()["off"])
        rec("all sixty seen after scrolling", through(), sheet().get("shown")); s.shot(f"{B}-ready")
        click("people:sheet-go")
        rec("saved, and the next ten", wait(lambda: sheet().get("start") == BATCH), sheet())
        rec("it says what it did", (sheet().get("last") or "") == "Added 57 to Sam. 3 are not Sam.", sheet().get("last"))
        click("people:sheet-undo")
        rec("Undo goes back to the batch with its three", wait(lambda: sheet().get("start") == 0 and sheet().get("off") == 3), sheet())
        time.sleep(4)
        f1, n1 = rows()
        listed = known + asked
        diff = {i: (f0[i], f1[i]) for i in listed if f0[i] != f1[i]}
        rec("after Undo every face is as it was", not diff and n0 == n1 and f1[lone][0] is None, (diff, n1 - n0, f1[lone]))

        open_window(); first = sheet()["batch"]
        click("people:sheet-face:1"); click("people:sheet-face:2"); click("people:sheet-face:4")
        no = [first[1], first[2], first[4]]
        if not through(): raise AssertionError("could not scroll through the batch")
        click("people:sheet-go", twice=True)
        wait(lambda: sheet().get("start") == BATCH, 20)
        wait(lambda: sheet().get("here") == 10, 20); g = tg().get("people:sheet-go"); p.mouse.click(g[0], g[1]); time.sleep(1.5)  # still on the button
        v = sheet(); rest = v.get("batch") or []
        rec("two quick clicks and one just after save one batch", v.get("start") == BATCH and len(rest) == 10 and not set(rest) & set(first), v)
        time.sleep(5)
        f2, n2 = rows()
        now = {i for i in f2 if f2[i][0] is not None}
        rec("exactly the 57 ticked faces are Sam's", now == set(known) | set(first) - set(no) and all(f2[i][0] == sam for i in now), (len(now), sorted(now ^ (set(known) | set(first) - set(no)))[:5]))
        rec("exactly the 3 unticked are not Sam", n2 - n0 == {(i, sam) for i in no} and n0 <= n2, n2 - n0)
        rec("the ten not answered are still a question", all(f2[i][0] is None and f2[i][3] == sam for i in rest), [f2[i] for i in rest][:3])
        rec("the lone look-alike is offered, not added", f2[lone][0] is None and f2[lone][3] == sam, f2[lone])

        up(); wait(lambda: ppl().get("questions"), 40)
        # The ten and the lone face are two questions: open the one with ten.
        k = wait(lambda: next((k for k in tg() if k.startswith("people:same-look:")), None), 40)
        if not k: raise AssertionError("no question with Look at all")
        no_k = k.replace("look", "no"); awake(int(no_k.rsplit(":", 1)[1])); click(no_k)
        rec("No on the card says so", wait(lambda: "10 are not Sam." in str((ppl().get("merge") or {}).get("note"))), ppl().get("merge"))
        click("message-bar:action"); wait(lambda: (ppl().get("merge") or {}).get("note") == "Undone")
        k = wait(lambda: next((k for k in tg() if k.startswith("people:same-look:")), None), 20)
        rec("its Undo brings the question back", k)
        if "message-bar:close" in tg(): click("message-bar:close")
        click(k, 20); wait(lambda: sheet().get("batch"), 20)
        rec("the rest is one question of ten", sorted(sheet()["batch"]) == sorted(rest), sheet())
        click("people:sheet-all")
        through(); rec("Untick all", sheet()["off"] == 10, sheet()["off"]); s.shot(f"{B}-none")
        click("people:sheet-go")
        rec("the window closes and says so", wait(lambda: not sheet() and "10 are not Sam." in str((ppl().get("merge") or {}).get("note"))), (sheet(), ppl().get("merge")))
        click("message-bar:action")
        rec("Undo is done", wait(lambda: (ppl().get("merge") or {}).get("note") == "Undone"), ppl().get("merge")); s.shot(f"{B}-undone")
        time.sleep(4)
        # Smoke: the page still takes a click and typing.
        click("photo-search"); p.keyboard.type("york", delay=40)
        rec("typing reaches the search box", wait(lambda: state()["home"]["photos"].get("query") == "york", 5), state()["home"]["photos"].get("query"))
        f3, n3 = rows()
        diff = {i: (f2[i], f3[i]) for i in rest + first + known if f2[i] != f3[i]}
        rec("after that Undo the ten are as they were, the others too", not diff and n3 == n2, (diff, n3 ^ n2))
        rec("still nobody else added", f3[lone][0] is None, f3[lone])

        # 5. From the start: take the 57 back first.
        def undo_all():
            with Index() as c: left = [r[0] for r in c.execute("SELECT id FROM merges WHERE undone = 0 ORDER BY id DESC")]
            up()
            for m in left:
                r = api.post(f"{base}/api/photos/people/merges/{m}/undo", data="{}", headers={"content-type": "application/json"})
                if not r.ok: invalid(f"undo of {m}: {r.status} {r.text()[:120]}")
            time.sleep(4); return len(left)
        undo_all(); f4, n4 = rows()
        if n4 != n0 or any(f4[i][0] != f0[i][0] for i in listed): invalid("not back at the start")
        open_window(); one = sheet()["batch"]
        for i in (1, 2, 4): click(f"people:sheet-face:{i}")
        if not through(): raise AssertionError("could not scroll through the batch")
        click("people:sheet-go"); wait(lambda: sheet().get("start") == BATCH, 20); wait(lambda: sheet().get("here") == 10, 20)
        two = sheet()["batch"]; click("people:sheet-face:1"); click("people:sheet-face:3")
        through(); rec("two unticked in the second batch", sheet()["off"] == 2, sheet()["off"])
        stopped = []
        def stop(route): stopped.append(route.request.post_data); route.abort()
        p.route("**/people/*/same", stop); click("people:sheet-go")
        rec("no answer: the window says it isn't known", wait(lambda: sheet().get("unsure") and "isn't known" in str(sheet().get("error"))) and stopped, (stopped, sheet()))
        s.shot(f"{B}-unsure")
        click("people:sheet-face:5"); rec("the ticks stand still", sheet()["off"] == 2, sheet()["off"])
        p.unroute("**/people/*/same"); click("people:sheet-undo")
        rec("Undo goes back to the first batch, to be looked at again", wait(lambda: sheet().get("start") == 0 and sheet().get("off") == 3 and sheet()["shown"] < BATCH), sheet())
        wait(lambda: sheet().get("here") == BATCH, 20); click("people:sheet-face:5"); more = sheet()["off"]; click("people:sheet-face:5")
        rec("the ticks can be changed again", (more, sheet()["off"]) == (4, 3), (more, sheet()["off"]))
        if not through(): raise AssertionError("could not scroll through the first batch again")
        click("people:sheet-go"); wait(lambda: sheet().get("start") == BATCH, 20)
        rec("the second batch still has its two unticked", sheet().get("batch") == two and sheet().get("off") == 2, sheet())
        through(); click("people:sheet-go")
        rec("saved to the end", wait(lambda: not sheet() and "Added 8 to Sam. 2 are not Sam." in str((ppl().get("merge") or {}).get("note"))), (sheet(), ppl().get("merge")))
        time.sleep(5); f5, n5 = rows()
        no5 = {one[1], one[2], one[4], two[1], two[3]}
        now = {i for i in f5 if f5[i][0] is not None}
        rec("exactly the ticked faces of both batches are Sam's", now == set(known) | (set(asked) - no5), sorted(now ^ (set(known) | (set(asked) - no5)))[:8])
        rec("exactly the unticked of both batches are not Sam", n5 - n0 == {(i, sam) for i in no5} and n0 <= n5, n5 ^ n0)
        rec("two batches to undo", undo_all() == 2); f6, n6 = rows()
        rec("undone, every face is as it was", n6 == n0 and not [i for i in listed if f6[i][0] != f0[i][0]], n6 ^ n0)
    except (AssertionError, KeyError, TypeError) as e:
        s.shot(f"{B}-stopped"); rec("ran to the end", False, repr(e))
print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
sys.exit(1 if FAILS else 0)
