#!/usr/bin/env python3
"""Card 654, real mouse and keys: a person's Faces tab shows each photo once, with the number of its copies.
Drawn pictures only. They are uploaded, and the server's own look-alike check decides which are copies; only the faces are
written into the index of the own test server (it is stopped for that, and again each time the index is read).
 Ada: one photo five times (the same file twice, saved again, smaller, other colours), two photos taken a moment apart,
 one and a cut-out of it, two others: 11 files, 7 faces. Bob has two copies of the first photo.
 1. The tab says 7 faces in 11 files; one face has the mark "5"; the moment pair and the cut-out stand alone.
 2. The mark lists the five files; Open opens the one clicked; Escape closes the window only.
 3. Ticked, "Not Sam…", removed: exactly its four face rows change, and Undo puts every row back. The same for Yes.
 4. Ada's answers name nothing of Bob's, and Bob sees 2 copies of his own.
 5. No picture and no look-alike row was written or removed.
 The part "light" is the same with the account set to Light: Photos stays dark.
SBK_PART=dark|light|both, SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card654-each-photo-once-input.py
Exit 1 on any FAIL, 3 (INVALID) when the test itself is broken."""
import io, json, os, random, sqlite3, struct, subprocess, sys, time
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N = os.environ.get("SBK_TESTN") or os.environ.get("TESTN") or str(int((os.environ.get("SBK_BASE") or ":3100").rstrip("/").rsplit(":", 1)[1]) - 3100)
FAILS = []


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)
def rec(what, ok, more=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(more)[:500], flush=True)
    if not ok: FAILS.append(what)
def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(0.15)
    return None


def scene(i, dx=0, mouth=0):
    """A drawn person in front of a busy drawn background."""
    from PIL import Image, ImageDraw, ImageFilter
    r = random.Random(i); im = Image.new("RGB", (1200, 800), tuple(r.randrange(60, 200) for _ in range(3))); d = ImageDraw.Draw(im)
    for _ in range(140):
        x, y, w = r.randrange(1200), r.randrange(800), r.randrange(20, 170)
        (d.ellipse if r.random() < 0.5 else d.rectangle)((x, y, x + w, y + r.randrange(20, 150)), fill=tuple(r.randrange(30, 235) for _ in range(3)))
    skin = [(240, 205, 175), (224, 172, 135), (190, 135, 95), (140, 92, 62)][i % 4]; hair = [(60, 40, 30), (150, 105, 55), (30, 30, 32), (112, 50, 28)][i % 4]
    d.ellipse((375 + dx, 60, 825 + dx, 590), fill=hair); d.ellipse((415 + dx, 175, 785 + dx, 660), fill=skin)
    for x in (515, 660): d.ellipse((x + dx, 360, x + 32 + dx, 400), fill=(30, 25, 25))
    d.ellipse((538 + dx, 510, 662 + dx, 545 + mouth), fill=(150, 70, 70))
    return im.filter(ImageFilter.GaussianBlur(1))


def jpg(im, q=93):
    b = io.BytesIO(); im.save(b, "JPEG", quality=q); return b.getvalue()


def pictures():
    from PIL import ImageEnhance
    hat, walk = scene(1), scene(2); same = jpg(hat); garden = scene(3)
    return {
        "Album/hat.jpg": same, "Shared album/hat.jpg": same, "Downloads/hat saved again.jpg": jpg(hat, 72),
        "Messages 2023/hat-small.jpg": jpg(hat.resize((720, 480)), 88), "Messages 2024/hat-colours.jpg": jpg(ImageEnhance.Color(hat).enhance(0.55)),
        "Album/walk-1.jpg": jpg(walk), "Album/walk-2.jpg": jpg(scene(2, dx=26, mouth=26)),
        "Album/garden.jpg": jpg(garden), "Album/garden-cut.jpg": jpg(garden.crop((60, 40, 1140, 760))),
        "Album/one.jpg": jpg(scene(4)), "Album/two.jpg": jpg(scene(5)),
    }, {"ZZBOB/hat.jpg": same, "ZZBOB/hat-tiny.jpg": jpg(hat.resize((900, 600)), 80)}


def emb(own, c):
    v = [0.0] * 512; v[0], v[2 + own] = 1.0, c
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


def run(light):
    tag = f"{B}-{'light' if light else 'dark'}"
    os.environ["SBK_LIGHT"] = "1" if light else ""
    with session(browser=B, verify_theme=False, fresh_user=True) as s:
        p, base = s.page, s.base; api = p.context.request
        p.set_viewport_size({"width": 1440, "height": 900})
        # Bob is new each time too: a part before this one left him pictures.
        run_id = str(int(time.time())); bobby = f"bob{run_id[-7:]}"; bob = s.browser.new_context(); own = s.owner_ctx()
        if not own.request.post(base + "/api/users", data={"username": bobby, "name": "Bob", "password": "bobspassword"}).ok: invalid("no account for Bob")
        own.close()
        if not bob.request.post(base + "/api/login", data={"username": bobby, "password": "bobspassword"}).ok: invalid("bob can't sign in")
        adas, bobs = pictures()
        def put(rq, who, files):
            tops, out = {}, {}
            for path, data in files.items():
                top, name = path.split("/")
                if top not in tops: tops[top] = rq.post(f"{base}/api/folders?name={top}").json()["path"]
                r = rq.post(f"{base}/api/files?folder={tops[top]}&name={name}&as_is=1", data=data, headers={"content-type": "image/jpeg"})
                if not r.ok: invalid(f"upload {r.status} {r.text()[:120]}")
                out[path] = f"{tops[top]}/{name}"
            if not rq.post(f"{base}/api/photos/enable?folder={who}").ok: invalid("photos on")
            ready = lambda: sum(x.get("state") == "ready" for x in rq.get(f"{base}/api/photos?all=1").json().get("photos") or []) >= len(files)
            if not wait(ready, 180): invalid("pictures never ready")
            return out
        at = {**put(api, s.user, adas), **put(bob.request, bobby, bobs)}

        def up(only=False):
            def ok():
                try: return api.get(f"{base}/api/photos?all=1").status == 200
                except Exception: return False
            if not wait(ok, 60): invalid("the server did not come back")
            if only: return
            p.goto(base + "/?app=photos&test", wait_until="commit"); p.wait_for_function("window.starsheets", timeout=180000)
            call("run('home:photos',{\"on\":true})"); time.sleep(1); call("run('home:photos:tab',{\"tab\":\"people\"})")
        def call(e): return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.{e})"))
        def state(): return call("state()").get("ok") or {}
        def ppl(): return state().get("home", {}).get("photos", {}).get("people", {}) or {}
        def page(): return ppl().get("page") or {}
        def tg(): return state().get("targets") or {}
        def click(name, secs=10, button="left"):
            r = wait(lambda: tg().get(name), secs)
            if not r: s.shot(f"{tag}-missing"); raise AssertionError(f"no {name} on screen; {sorted(k for k in tg() if k.startswith(('people:', 'face:')))[:14]}")
            p.mouse.move(r[0], r[1]); time.sleep(0.1); p.mouse.click(r[0], r[1], button=button); time.sleep(0.5)

        # The server's own verdicts on the copies.
        pairs = [("Album/hat.jpg", x) for x in ("Downloads/hat saved again.jpg", "Messages 2023/hat-small.jpg", "Messages 2024/hat-colours.jpg")]
        apart = [("Album/walk-1.jpg", "Album/walk-2.jpg"), ("Album/garden.jpg", "Album/garden-cut.jpg")]
        thumb = verdict = {}
        for _ in range(8):
            for rq in (api, bob.request): rq.get(f"{base}/api/photos/lookalikes")
            time.sleep(15)
            with Index() as c:
                thumb = {k: c.execute("SELECT COALESCE(thumb, hash) FROM photos WHERE path = ?", (v,)).fetchone()[0] for k, v in at.items()}
                verdict = {(a, b): (v, r) for a, b, v, r in c.execute("SELECT a, b, verdict, reason FROM lookalike_pair")}
            up(only=True)
            of = lambda x, y: verdict.get(tuple(sorted((thumb[x], thumb[y]))))
            if all((of(*x) or (0,))[0] == 1 for x in pairs) and all(of(*x) for x in apart): break
        print("the server's verdicts:", {f"{x} / {y}": of(x, y) for x, y in pairs + apart}, flush=True)
        if not all((of(*x) or (0,))[0] == 1 for x in pairs): invalid("the look-alike check did not find the copies")

        with Index() as c:
            for t in ("faces", "people", "person_names", "face_not", "merges", "face_confirmed"): c.execute(f"DELETE FROM {t}")
            c.execute("INSERT INTO settings(k, v) VALUES('faces', 'on') ON CONFLICT(k) DO UPDATE SET v = 'on'")
            sam = c.execute("INSERT INTO people(name, created) VALUES('', 0)").lastrowid
            for u in (s.user, bobby): c.execute("INSERT INTO person_names(person, user, name) VALUES(?, ?, 'Sam')", (sam, u))
            face = {}
            for i, k in enumerate(at):
                t = thumb[k]
                if t in face: continue
                px = 100 if "small" in k or "tiny" in k else 200
                face[t] = c.execute("INSERT INTO faces(thumb, model, x, y, w, h, score, px, emb, person, hash) VALUES(?, 'auraface', ?, 0.2, 0.33, 0.62, 0.95, ?, ?, ?, ?)",
                                    (t, 0.36 if k.endswith("walk-2.jpg") else 0.34, px, emb(i, 3.0 if "colours" in k else 0.1 + i / 100), sam, t)).lastrowid
                c.execute("INSERT OR IGNORE INTO faces_done(thumb, model, detect) VALUES(?, 'auraface', 99)", (t,))
        mine = {face[thumb[k]] for k in adas}; four = {face[thumb[k]] for k in ["Album/hat.jpg"] + [x for _, x in pairs]}
        if (len(mine), len(four)) != (10, 4): invalid(f"faces: {len(mine)}, {len(four)}")

        def rows():
            with Index() as c:
                f = {r[0]: r[1:] for r in c.execute("SELECT id, thumb, person, auto, grp, suggest, hidden, x, y, w, h, px FROM faces")}
                ok = set(c.execute("SELECT face, person FROM face_confirmed")) if c.execute("SELECT 1 FROM sqlite_master WHERE name = 'face_confirmed'").fetchone() else set()
                rest = (list(c.execute("SELECT path, size, hash, thumb FROM photos ORDER BY path")), sorted(c.execute("SELECT a, b, verdict, reason FROM lookalike_pair")))
                no = set(c.execute("SELECT face, person FROM face_not"))
            up(only=True); return f, ok, no, rest
        def to_faces():
            up(); click("person:0", 40)
            if not wait(lambda: page().get("photos_total") == 11, 20): raise AssertionError(f"Sam's page: {page()}")
            time.sleep(0.5); t = wait(lambda: next((k for k in tg() if k.startswith("tab:Faces")), None)); click(t); time.sleep(2.5); return t
        def the_mark(): return next((k for k in tg() if k.startswith("people:face-copies:")), None)

        try:
            start = rows()
            if not api.post(base + "/api/me/appearance", data={"scheme": "light" if light else "dark"}).ok: invalid("no colour scheme")
            up(); s.ensure_theme(True)  # Photos is always dark, also for somebody who chose Light
            t = to_faces()
            rec(f"{tag}: the tab says 7 faces, 11 files", t == "tab:Faces 7" and page().get("photos_total") == 11, (t, page()))
            marks = [k for k in tg() if k.startswith("people:face-copies:")]
            rec(f"{tag}: seven faces, one with the mark", len([k for k in tg() if k.startswith("face:")]) == 7 and len(marks) == 1, (marks, page()))
            p.mouse.move(700, 850); time.sleep(0.5); s.shot(f"{tag}-faces")
            q = lambda rq, more="": rq.get(f"{base}/api/photos/people/p{sam}/faces?copies=1{more}").json()
            a, b = q(api), q(bob.request)
            tile = next((f for f in a["faces"] if f.get("copies")), {"copies": []})
            files = [i for c in tile["copies"] for i in c["files"]]
            rec(f"{tag}: the tile has exactly the five files and four faces", len(files) == len(set(files)) == 5 and {c["face"] for c in tile["copies"]} == four, tile)
            his = [i for f in b["faces"] for c in f.get("copies", []) for i in c["files"]]
            told = json.dumps(a) + json.dumps(api.get(f"{base}/api/photos/people/p{sam}?copies=1").json())
            rec(f"{tag}: Bob sees two copies, his own, and Ada nothing of them", len(his) == 2 and not set(his) & set(files) and "ZZBOB" not in told and not any(i in told for i in his), (his, b))
            check, only = page().get("to_check"), q(api, "&check=1")
            rec(f"{tag}: 'to check' and the list agree", check == only["total"] == len(only["faces"]) == api.get(f"{base}/api/photos/people/p{sam}?copies=1").json()["to_check"], (check, only["total"]))
            print("to check:", check, "the tile is one of them:", any(f.get("copies") for f in only["faces"]), flush=True)
            old = api.get(f"{base}/api/photos/people/p{sam}/faces").json()
            rec(f"{tag}: a page that was already open gets the old list", old["total"] == 10 and not any("copies" in f for f in old["faces"]), old["total"])

            m = the_mark(); click(m)
            rec(f"{tag}: the window lists five files", all(f"people:copy:{i}" in tg() for i in range(5)) and "people:copy:5" not in tg() and ppl().get("copies") == 5, ppl().get("copies"))
            time.sleep(1); s.shot(f"{tag}-window")
            p.keyboard.press("Escape"); time.sleep(0.6)
            rec(f"{tag}: Escape closes the window, the page stays", ppl().get("copies") is None and the_mark() == m, ppl().get("copies"))
            click(m); click("people:copy-open:2")
            v = wait(lambda: state()["home"]["photos"].get("viewer"), 10)
            rec(f"{tag}: Open opens that file", v and "saved again" in json.dumps(v), v); time.sleep(1); s.shot(f"{tag}-opened")
            p.keyboard.press("Escape"); wait(lambda: not state()["home"]["photos"].get("viewer"), 10); time.sleep(0.5)

            i = int(m.rsplit(":", 1)[1])
            click(f"people:face-select:{i}")
            rec(f"{tag}: one tick, the four faces", set(ppl().get("selected") or []) == four, ppl().get("selected")); s.shot(f"{tag}-ticked")
            click("people:remove-selected"); time.sleep(0.5); s.shot(f"{tag}-question"); click("people:remove-yes")
            note = lambda: str((ppl().get("fix") or {}).get("note"))
            rec(f"{tag}: the message", wait(lambda: note().startswith("Removed 1 face (5 copies) from Sam."), 10), note()); time.sleep(1.5); s.shot(f"{tag}-removed")
            rec(f"{tag}: six faces left", wait(lambda: page().get("faces_total") == 6, 10), page())
            left = {f["face"] for f in api.get(f"{base}/api/photos/people/p{sam}/faces").json()["faces"]}
            rec(f"{tag}: exactly the four are gone", left == mine - four, left)
            click("message-bar:action"); rec(f"{tag}: Undone", wait(lambda: note() == "Undone.", 10), note())
            time.sleep(4); now = rows()
            rec(f"{tag}: after Undo every face row is as it was", now[:3] == start[:3], [(k, start[0][k], now[0].get(k)) for k in start[0] if start[0][k] != now[0].get(k)])

            to_faces(); m = the_mark(); r = tg()[m]
            click(m, button="right"); wait(lambda: "people:face-menu" in tg(), 5); s.shot(f"{tag}-menu")
            yes = "people:ctx-confirm" in tg()
            p.keyboard.press("Escape"); time.sleep(0.4)
            click(f"people:face-select:{int(m.rsplit(':', 1)[1])}"); click("people:confirm-selected")
            rec(f"{tag}: Yes for the photo", wait(lambda: note() == "Confirmed 1 face (5 copies) as Sam.", 10), (note(), yes)); time.sleep(3)
            now = rows()
            rec(f"{tag}: exactly the four are confirmed", {f for f, _ in now[1] - start[1]} == four, now[1] - start[1])
            rec(f"{tag}: no picture and no look-alike row changed", now[3] == start[3], "")

            to_faces()
            for w in (1200, 640):
                p.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5); s.shot(f"{tag}-faces-{w}")
                click(the_mark()); time.sleep(0.8); s.shot(f"{tag}-window-{w}")
                rec(f"{tag}: {w} wide: Open is in the window", "people:copy-open:0" in tg() and tg()["people:copy-open:0"][0] < w - 20, tg().get("people:copy-open:0"))
                click("people:copies-close")
                rec(f"{tag}: {w} wide: Close closes", ppl().get("copies") is None, ppl().get("copies"))
            p.set_viewport_size({"width": 1440, "height": 900}); time.sleep(0.8)
            click("photo-search"); p.keyboard.type("hat", delay=40)
            rec(f"{tag}: typing reaches the search box", wait(lambda: state()["home"]["photos"].get("query") == "hat", 5), state()["home"]["photos"].get("query"))
        except (AssertionError, KeyError, TypeError, StopIteration) as e:
            s.shot(f"{tag}-stopped"); rec(f"{tag}: ran to the end", False, repr(e))


if not N: invalid("no test server number (SBK_TESTN)")
for light in {"dark": [False], "light": [True]}.get(os.environ.get("SBK_PART") or "", [False, True]): run(light)
print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
sys.exit(1 if FAILS else 0)
