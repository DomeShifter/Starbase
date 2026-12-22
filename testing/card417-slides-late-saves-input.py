#!/usr/bin/env python3
"""Card 417 real input: Slides never puts older unsaved work over a newer file, and never drops typing.
ada types in a real browser; bob saves through the API; failed, slow and cut requests are made by the script.
  open / back / restore : ada's save fails, bob saves, ada opens Version history (and goes back from the
      oldest version, or restores it), then saves work again. WANTED: bob's file (or the restored one) stays,
      ada's words are in a "(conflicted copy)", and she is told.
  cut / slow : back from an older version while the current file gets no answer (or a late one): typing does
      nothing, a message shows, the newest file comes back by itself and can then be edited.
  moving : the folder moves while she types: the words are on the server once it ends, never "saved" before.
  fast : typing on while each save takes 3 s: everything is saved and there is no conflicted copy.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, subprocess, sys, time, traceback, urllib.parse, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["open", "back", "restore", "fast"]  # "cut", "slow", "moving": card 417 part 2, named on the command line until then
PASSWORDS = {"bob": "bobspassword"}
J = {"content-type": "application/json"}
_bob = {}


def q(x):
    return urllib.parse.quote(x, safe="")


def words(b):
    """The words on the slides of a .pptx (raises when it is not one: never an empty answer)."""
    z = zipfile.ZipFile(io.BytesIO(b))
    names = sorted(n for n in z.namelist() if re.fullmatch(r"ppt/slides/slide\d+\.xml", n))
    assert names, "no slides in the file"
    return " | ".join(html.unescape("".join(re.findall(r"<a:t(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


def replaced(b, old, new):
    src, out, hits = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO(), 0
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename.endswith(".xml"):
                hits += d.count(old.encode())
                d = d.replace(old.encode(), new.encode())
            z.writestr(i, d)
    assert hits, f"{old!r} is not in the file"
    return out.getvalue()


class Deck:
    """One presentation of ada's, its page, and what the page's requests meet on their way."""

    def __init__(self, s, case):
        self.s, self.case, self.res = s, case, {}
        self.save_error = False      # the server answers 500 to saves
        self.save_delay = 0          # seconds before a save goes on
        self.reads = None            # what the next read of the file meets: "cut" / "slow"
        self.held, self.moving, self.puts = [], False, []
        self.stem = f"c417-{case}-{secrets.token_hex(3)}"
        r = s.ctx.request.post(s.base + f"/api/new?kind=slides&name={self.stem}&folder=&token={self.stem}")
        s.need(r.status < 300, "presentation made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        r = s.ctx.request.post(s.base + f"/api/files/{self.fid}/sharing", data='{"people":{"bob":"edit"}}', headers=J)
        s.need(r.status < 400, "shared with bob", (r.status, r.text()[:200]))
        s.pg.route("**/api/files**", self.meet)
        s.open("slides", path=f"/slides/?file={self.fid}&test")
        s.need(s.wait_for(lambda: self.shell().get("serverName") and self.dump(), 40), "opened")
        s.pg.wait_for_timeout(2000)

    def meet(self, route):
        r = route.request
        mine = r.url.split("?")[0].endswith(f"/api/files/{self.fid}")
        if r.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url):
            self.puts.append((self.save_error, r.headers.get("if-match", "")))
            if self.save_error:
                return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
            if self.save_delay:
                self.s.pg.wait_for_timeout(self.save_delay * 1000)
        elif r.method == "POST" and "/api/files?" in r.url and self.save_error:
            return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        elif r.method == "GET" and mine and self.reads:
            how, self.reads = self.reads, None
            if how == "cut":
                return route.abort()
            self.held.append(route)
            return None
        elif r.method == "GET" and r.url.endswith("/sharing") and self.moving:
            a = route.fetch()
            return route.fulfill(response=a, body=json.dumps({**a.json(), "moving": True}))
        return route.continue_()

    def shell(self):
        return self.s.snapshot("shell") or {}

    def page(self):
        return (self.shell().get("history") or {}).get("page")

    def dump(self):
        return self.s.snapshot("shapeDump") or ""

    def saved(self):
        docs = self.s.snapshot("documents") or []
        return self.shell().get("saved") == "saved" and bool(docs) and not any(d["dirty"] for d in docs)

    def get(self, path):
        r = self.s.ctx.request.get(self.s.base + path)
        assert r.status == 200, f"{path}: {r.status}"
        return r

    def server(self, fid=None):
        return words(self.get(f"/api/files/{fid or self.fid}").body())

    def copies(self):
        return [f["id"] for f in self.get("/api/files").json()["files"] if self.stem in f["name"] and "conflicted" in f["name"]]

    def edit(self):
        self.s.pg.mouse.dblclick(758, 320)
        self.s.pg.wait_for_timeout(500)
        self.s.pg.keyboard.press("Control+End")

    def type(self, text):
        self.edit()
        self.s.pg.keyboard.type(text, delay=20)
        self.s.pg.wait_for_timeout(300)
        self.s.pg.keyboard.press("Escape")

    def put_as_bob(self, old, new):
        s = self.s
        if "r" not in _bob:
            _bob["r"] = s.pw.request.new_context()
            a = _bob["r"].post(s.base + "/api/login", data=json.dumps({"username": "bob", "password": PASSWORDS["bob"]}), headers=J)
            assert a.status == 200, f"bob's sign-in: {a.status}"
        a = _bob["r"].get(f"{s.base}/api/files/{self.fid}")
        b = _bob["r"].put(f"{s.base}/api/files/{self.fid}", data=replaced(a.body(), old, new), headers={"If-Match": a.headers["etag"]})
        assert b.status == 200, f"bob's save: {b.status} {b.text()[:200]}"

    def typed_and_saved(self, text):
        self.type(text)
        self.s.need(self.s.wait_for(lambda: text in self.server() and self.saved(), 40), f"{text} saved")

    def pick_oldest(self, gone):
        s = self.s
        rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
        assert s.wait_for(rows, 20, 0.2), "no older version in the panel"
        kept = self.get(f"/api/files/{self.fid}/versions").json()
        kept = kept["versions"] if isinstance(kept, dict) else kept
        oldest = f"history:row-{kept[-1]['v']}"
        s.click_text(oldest if oldest in rows() else rows()[-1])
        assert s.wait_for(lambda: self.page() == "older" and gone not in self.dump(), 20, 0.2), "the older version never showed"

    def notice_has(self, *parts, secs=40):
        return bool(self.s.wait_for(lambda: all(p in (self.shell().get("notice") or "") for p in parts), secs, 0.2))


def failed_save(d):
    """open, back, restore."""
    s, how = d.s, d.case
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error = True
        d.type("ADATWO")
        s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a save failed")
        d.put_as_bob("ADAONE", "BOBNEW")
        s.need("BOBNEW" in d.server(), "bob's words are the file")
    s.click_text("save-icon")
    if how != "open":
        d.pick_oldest("ADATWO")
        s.click_text("history:close" if how == "back" else "history:restore")
    s.pg.wait_for_timeout(2000)
    d.res["waiting work still counts as unsaved"] = d.shell().get("saved") != "saved"
    d.save_error = False
    kept = f'{d.stem}.pptx" was restored' if how == "restore" else "Someone else changed"
    d.res["she is told"] = d.notice_has(kept, "(conflicted copy)")
    s.shot(f"{how}-told")
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "ADATWO" in d.server(d.copies()[0])
    d.res["then saved"] = bool(s.wait_for(d.saved, 20))
    s.pg.wait_for_timeout(17000)  # past one more retry time
    t = d.server()
    d.res["newer file untouched"] = "ADATWO" not in t and ("BOBNEW" not in t if how == "restore" else "BOBNEW" in t)
    d.res["page shows the right one"] = ("ADATWO" in d.dump()) == (how != "restore") and "BOBNEW" not in d.dump()
    # Work goes on: the next edit is saved without another copy.
    if d.shell().get("historyOpen"):
        s.click_text("history:close")
    d.type("AFTER")
    where = d.fid if how == "restore" else d.copies()[0]
    d.res["next edit saved"] = bool(s.wait_for(lambda: "AFTER" in d.server(where), 40)) and len(d.copies()) == 1
    print(f"  file={t!r} puts={d.puts}", flush=True)


def slow_way_back(d):
    """cut, slow."""
    s = d.s
    with s.setup():
        d.typed_and_saved("FIRST")
        d.put_as_bob("FIRST", "NEWEST")
        s.open("slides", path=f"/slides/?file={d.fid}&test")
        s.need(s.wait_for(lambda: "NEWEST" in d.dump(), 40), "newest file on the page")
        s.click_text("save-icon")
        d.pick_oldest("NEWEST")
    d.reads = d.case
    s.click_text("history:close")
    assert s.wait_for(lambda: d.reads is None, 10, 0.1), "the page never read the current file"
    d.edit()
    s.pg.keyboard.type("EDIT", delay=20)
    d.res["nothing can be typed meanwhile"] = d.page() == "returning" and "EDIT" not in d.dump()
    d.res["a plain message"] = d.notice_has("Couldn't reach the server" if d.case == "cut" else "slow to answer", secs=15)
    s.shot(f"{d.case}-message")
    for r in d.held:
        r.continue_()
    d.res["the newest file comes back"] = bool(s.wait_for(lambda: d.page() == "live" and "NEWEST" in d.dump(), 20, 0.2))
    d.res["nothing was saved meanwhile"] = "NEWEST" in d.server() and "EDIT" not in d.server()
    s.hook("slide.new")
    before = len(d.puts)
    d.res["then editing works"] = bool(s.wait_for(lambda: len(d.puts) > before and d.saved(), 30)) and d.server().count("|") == 1 and "NEWEST" in d.server()
    d.res["no copy"] = d.copies() == []


def moving(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("BEFORE")
        d.edit()
    n, d.moving = 0, True
    while n < 40 and not d.shell().get("viewOnly"):
        s.pg.keyboard.type("x")
        s.pg.wait_for_timeout(350)
        n += 1
    assert d.shell().get("viewOnly"), "the page never noticed the move"
    s.pg.keyboard.type("LATE", delay=50)
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(5000)
    d.res["typed words on the page"] = "LATE" in d.dump()
    d.res["not on the server, and not called saved"] = "LATE" not in d.server() and not d.saved()
    s.shot("moving")
    d.moving = False
    d.res["saved after the move"] = bool(s.wait_for(lambda: "LATE" in d.server() and d.saved(), 40))
    d.res["no copy"] = d.copies() == []


def fast(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("START")
        d.edit()
    d.save_delay = 3
    before = len(d.puts)
    for i in range(8):
        s.pg.keyboard.type(f" word{i}", delay=30)
        s.pg.wait_for_timeout(2300)
    s.pg.keyboard.press("Escape")
    d.save_delay = 0
    d.res["all of it saved"] = bool(s.wait_for(lambda: "word7" in d.server() and d.saved(), 40))
    d.res["saved while typing"] = len(d.puts) - before >= 3
    d.res["no needless copy"] = d.copies() == []
    # Smoke: click a thumbnail-side area and wheel over the slide; the page still answers.
    s._at(640, 450)
    subprocess.run(["xdotool", "click", "--repeat", "3", "5"])
    s.pg.wait_for_timeout(800)
    d.res["smoke: still live"] = d.page() == "live"


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in("ada")
                    d = Deck(s, case)
                res = d.res
                {"cut": slow_way_back, "slow": slow_way_back, "moving": moving, "fast": fast}.get(case, failed_save)(d)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
