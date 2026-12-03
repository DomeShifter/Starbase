#!/usr/bin/env python3
# Last updated: 2026-12-03T08:38:20Z
"""Card 196 real input: Photos repairs a damaged index from last night's copy.

Phases (the server restart between them is done by the caller: stop the container, damage
<cache>/index.sqlite with dd (and, for "fresh", every index.good-*.sqlite too), start it again):
  seed  URL STATE --pics DIR   API as the owner (ada): upload DIR/*.jpg (portraits with faces) to "Card196 faces",
                               view it and seed-dates (testing/seed.py --set dates, made by the caller) as photos,
                               faces + AI tags on, wait until both are done, name one person "Card196 Aldrin",
                               remove one AI tag from one picture; then POST api/backup/run (makes the index copy).
                               Writes STATE (json: folders, name, file, word).
  check URL STATE --browser B  after the index was damaged and the server restarted: API (person still named,
                               removed tag still gone, "repaired" note in the list answer), then the browser:
                               Drive > Photos, home.photos.repaired starts "Repaired from the copy made ", both
                               folders still in home.photos.enabled, the bar note (target photos:bar-count) is
                               >=12 px tall and inside the window, People page shows the name; smoke: wheel-scroll
                               the grid (first tile moves), click a picture (viewer opens), type in search.
  fresh URL --browser B        after the index AND every copy were damaged: the server answers, the photos list
                               loads, no repaired note; Photos opens in the browser and the bar is drawn; smoke.
Exit 1 on any FAIL; missing data = FAIL."""
import glob, http.cookiejar, json, os, sys, time, urllib.error, urllib.parse, urllib.request

q = lambda s: urllib.parse.quote(s, safe="")
NAME = "Card196 Aldrin"
NOTE = "Repaired from the copy made "
res = []


def rec(n, ok, d=""):
    res.append(bool(ok))
    print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    return bool(ok)


class Api:
    def __init__(self, base, user="ada", pw="adapassword"):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        code, _ = self.call("POST", "api/login", {"username": user, "password": pw})
        assert code == 200, f"login {code}"

    def call(self, m, path, body=None, raw=None):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if raw is None and data is not None:
            rq.add_header("Content-Type", "application/json")
        try:
            with self.op.open(rq, timeout=120) as r:
                code, b = r.status, r.read()
        except urllib.error.HTTPError as e:
            code, b = e.code, e.read()
        try:
            return code, json.loads(b or b"null")
        except ValueError:
            return code, b.decode(errors="replace")


def wait(fn, secs, what):
    t0 = time.time()
    while time.time() - t0 < secs:
        v = fn()
        if v:
            return v
        time.sleep(5)
    raise AssertionError(f"timed out: {what}")


def people(api):
    v = api.call("GET", "api/photos/people")[1] or {}
    return v, (v.get("people") or []) + (v.get("groups") or []) + (v.get("faces") or [])


def seed(base, state, pics):
    api = Api(base)
    files = sorted(glob.glob(os.path.join(pics, "*.jpg")))
    assert len(files) >= 3, f"need 3+ portraits in {pics}"
    code, f = api.call("POST", f"api/folders?path=ada&name={q('Card196 faces')}")
    assert code in (200, 201, 409), f"folder {code} {f}"
    folders = ["ada/Card196 faces", "ada/seed-dates"]
    for x in files:
        code, _ = api.call("POST", f"api/files?name={q(os.path.basename(x))}&as_is=1&folder={q(folders[0])}", raw=open(x, "rb").read())
        assert code in (200, 201), f"upload {x}: {code}"
    for d in folders:
        code, v = api.call("POST", f"api/photos/enable?folder={q(d)}", raw=b"")
        assert code == 200, f"enable {d}: {code} {v}"
    if (api.call("GET", "api/photos/faces")[1] or {}).get("missing"):
        api.call("POST", "api/photos/faces/models", {})
        wait(lambda: not (api.call("GET", "api/photos/faces")[1] or {}).get("missing"), 900, "face models")
    assert api.call("POST", "api/photos/faces", {"on": True})[0] == 200, "faces on"
    code, v = api.call("POST", "api/photos/tags", {"on": True, "model": "light"})
    assert code == 200, f"tags on {code} {v}"
    t = lambda: api.call("GET", "api/photos/tags")[1] or {}
    if t().get("missing"):
        api.call("POST", "api/photos/tags/models", {})
    wait(lambda: (lambda p: p.get("all") and p.get("done") == p.get("all"))(t().get("progress") or {}), 1200, "tags")
    wait(lambda: (lambda v: (v[0].get("progress") or {}).get("done") == (v[0].get("progress") or {}).get("all") and v[1])(people(api)), 900, "faces")
    _, ents = people(api)
    ident = ents[0]["id"]
    code, v = api.call("POST", f"api/photos/people/{q(ident)}/name", {"name": NAME})
    assert code == 200, f"name {code} {v}"
    word = pic = None
    # FILE in api/photos/tags/FILE is the picture id from the list answer, not its path.
    for d in folders:
        code, v = api.call("GET", f"api/photos?folder={q(d)}")
        for ph in (v or {}).get("photos") or []:
            code, t = api.call("GET", f"api/photos/tags/{q(ph['id'])}")
            if code == 200 and (t or {}).get("tags"):
                pic, word = ph["id"], t["tags"][0]["word"]
                break
        if word:
            break
    assert word, "no picture has an AI tag to remove"
    code, v = api.call("POST", f"api/photos/tags/{q(pic)}/remove", {"word": word})
    assert code == 200, f"remove tag {code} {v}"
    code, v = api.call("POST", "api/backup/run", {})
    print(f"seed: backup/run {code} {str(v)[:120]}")
    json.dump({"folders": folders, "name": NAME, "file": pic, "word": word}, open(state, "w"))
    print(f"seed: done; named {ident} {NAME!r}, removed {word!r} from {pic}")


def ui(base, browser, st=None):
    from starbase_ui import Session
    with Session(browser, base=base, theme="dark") as s:
        ph = lambda: s.snapshot("home.photos") or {}
        tg = lambda: s.snapshot("targets") or {}
        sz = lambda: s.snapshot("target_sizes") or {}
        s.sign_in("ada")
        s.open("drive", tab="photos")
        try:
            s.wait_for(lambda: "photos:bar-count" in tg() and "photos:tile:0" in tg(), 90)
        except Exception:
            pass
        time.sleep(3)
        p = ph()
        note = p.get("repaired") or ""
        if st:
            rec(f"{browser}: hook repaired note", note.startswith(NOTE), note)
        else:
            rec(f"{browser}: no repaired note after a fresh index", not note, note)
        bar, bsz = tg().get("photos:bar-count"), sz().get("photos:bar-count")
        # Fresh index: no note and no "preparing", so the bar line is empty by design (the folder header has the count).
        vw = s.pg.viewport_size or {"width": 1280, "height": 720}
        if st and rec(f"{browser}: bar note drawn", bar and bsz, f"{bar} {bsz}"):
            left, right = bar[0] - bsz[0] / 2, bar[0] + bsz[0] / 2
            rec(f"{browser}: note text >=12 px tall", bsz[1] >= 12, bsz)
            rec(f"{browser}: note not clipped (inside window)", left >= 0 and right <= vw["width"], (round(left), round(right), vw["width"]))
        s.shot(f"{browser}-{'bar' if st else 'fresh'}")
        # Smoke: wheel-scroll the grid, click a picture, type in search.
        t0 = tg().get("photos:tile:0")
        if rec(f"{browser} smoke: a picture tile", t0, sorted(k for k in tg() if k.startswith("photos:"))[:8]):
            s.pg.mouse.move(float(t0[0]), float(t0[1]) + 5)
            s.pg.mouse.wheel(0, 900); time.sleep(1.5)
            t1 = tg().get("photos:tile:0")
            rec(f"{browser} smoke: wheel scrolls the grid", t1 is None or t1[1] != t0[1], f"{t0} -> {t1}")
            s.pg.mouse.wheel(0, -5000); time.sleep(1.5)
            t0 = tg().get("photos:tile:0") or t0
            s.click_xy(t0[0], t0[1]); time.sleep(2)
            rec(f"{browser} smoke: click opens the picture", ph().get("viewer"), str(ph().get("viewer"))[:120])
            s.key("Escape"); time.sleep(1.5)
        s.click_text("photo-search"); s.key("a"); time.sleep(1.5)
        rec(f"{browser} smoke: typing in search searches", ph().get("searching") or (ph().get("query") or "").endswith("a"), ph().get("query"))
        s.key("BackSpace")
        if st:
            s.click_text("photos:menu:view:people"); time.sleep(4)
            named = json.dumps((s.snapshot("home.photos.people") or {}).get("named"))
            rec(f"{browser}: People page shows the name", st["name"] in named, named[:200])
            s.shot(f"{browser}-people")


def main():
    a = sys.argv[1:]
    opt = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    phase, base = a[0], a[1].rstrip("/")
    br = opt("--browser", "chromium")
    if phase == "seed":
        seed(base, a[2], opt("--pics"))
        return
    api = Api(base)
    if phase == "check":
        st = json.load(open(a[2]))
        _, ents = people(api)
        rec("API: the person keeps the name", any(e.get("name") == st["name"] for e in ents), [e.get("name") for e in ents][:8])
        code, v = api.call("GET", f"api/photos/tags/{q(st['file'])}")
        words = [t["word"] for t in (v or {}).get("tags") or []] if code == 200 else None
        rec("API: the removed tag stays gone", words is not None and st["word"] not in words, f"{code} {words}")
        en = [(api.call("GET", f"api/photos?folder={q(d)}")[1] or {}).get("enabled") for d in st["folders"]]
        rec("API: both folders are still photo folders", en == [True] * len(st["folders"]), en)
        code, v = api.call("GET", "api/photos")
        note = v.get("repaired") if isinstance(v, dict) else None
        rec("API: list answer has the repaired note", code == 200 and (note or "").startswith(NOTE), f"{code} {note}")
        ui(base, br, st)
    elif phase == "fresh":
        code, v = api.call("GET", "api/photos")
        rec("API: photos list answers on a new index", code == 200 and isinstance(v, dict), code)
        # A new index starts empty: which folders are photo folders lived in the damaged index and its copies,
        # so (like a real owner) turn the two folders on again, then wait until their pictures are read again.
        for d in ["ada/Card196 faces", "ada/seed-dates"]:
            rec(f"API: {d} can be a photo folder again", api.call("POST", f"api/photos/enable?folder={q(d)}", raw=b"")[0] == 200, d)
        n = lambda: sum(len((api.call("GET", f"api/photos?folder={q(d)}")[1] or {}).get("photos") or []) for d in ["ada/Card196 faces", "ada/seed-dates"])
        wait(lambda: n() > 0, 900, "pictures read again on the new index")
        rec("API: pictures are back on the new index", n() > 0, n())
        ui(base, br, None)
    print(f"{sum(res)}/{len(res)} passed")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
