#!/usr/bin/env python3
"""Card 418 real input: Docs never puts older unsaved work, or a blank page, over a file.
ada types in a real browser; bob saves through the API; failed and held requests are made by the script.
  back / restore : ada's save fails, bob saves, ada looks at the oldest version and goes back (or restores
      it), then saves work again. WANTED: bob's file (or the restored one) stays, ada's words are in a
      "(conflicted copy)", and she is told.
  guest : the same as restore, for someone who may edit the file but add nothing to its folder. WANTED: the
      copy is in their own files, and the message says so.
  send : Send on the unsent-changes bar while a save is on its way. WANTED: the file keeps the newer words,
      the kept ones become one copy, and they are not offered again when the file is opened again.
  cut / text / locked : a damaged file, a text file named .docx, a locked file after Cancel. WANTED: the page
      says why, typing does nothing, the file stays byte for byte.
  fast : typing on while each save takes 3 s: everything is saved and there is no conflicted copy.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, subprocess, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["back", "restore", "guest", "send", "cut", "text", "locked", "fast"]
PASSWORDS = {"ada": "adapassword", "bob": "bobspassword"}
J = {"content-type": "application/json"}
_api = {}


def words(b):
    """The words in a .docx (raises when it is not one: never an empty answer)."""
    x = zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml").decode()
    return html.unescape("".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", x)))


def replaced(b, old, new):
    src, out, hits = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO(), 0
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename == "word/document.xml":
                hits += d.count(old.encode())
                d = d.replace(old.encode(), new.encode())
            z.writestr(i, d)
    assert hits, f"{old!r} is not in the file"
    return out.getvalue()


def api(s, user):
    """`user`'s own requests, without a page."""
    if user not in _api:
        r = s.pw.request.new_context()
        a = r.post(s.base + "/api/login", data=json.dumps({"username": user, "password": PASSWORDS[user]}), headers=J)
        assert a.status == 200, f"{user}'s sign-in: {a.status}"
        _api[user] = r.storage_state()
    return s.pw.request.new_context(storage_state=_api[user])


class Doc:
    """One document of ada's, its page, and what the page's requests meet on their way."""

    def __init__(self, s, case):
        self.s, self.case, self.res = s, case, {}
        self.save_error = self.cut = False  # the server answers 500 to saves / nothing gets through
        self.save_delay = 0                 # seconds before a save goes on
        self.hold, self.held, self.puts = False, [], []
        self.stem = f"c418-{case}-{secrets.token_hex(3)}"
        guest = case == "guest"  # bob has the page, on ada's file
        self.owner = api(s, "ada")
        self.other = self.owner if guest else api(s, "bob")
        r = self.owner.post(s.base + f"/api/new?kind=doc&name={self.stem}&folder=&token={self.stem}")
        s.need(r.status < 300, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        self.share(self.fid)
        self.open(self.fid)
        s.need(s.wait_for(lambda: self.page() == "live" and self.shell().get("title"), 40), "opened")

    def share(self, fid):
        r = self.owner.post(self.s.base + f"/api/files/{fid}/sharing", data='{"people":{"bob":"edit"}}', headers=J)
        self.s.need(r.status < 400, "shared with bob", (r.status, r.text()[:200]))

    def open(self, fid):
        """The file in a new tab (a closed tab asks nothing)."""
        s = self.s
        if not s.pg.is_closed():
            s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        s.pg.route("**/api/**", self.meet)
        s.open("docs", path=f"/docs/?file={fid}&test")
        s.pg.wait_for_timeout(1500)

    def meet(self, route):
        r = route.request
        if self.cut:
            return route.abort()
        saves = r.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url)
        if saves:
            self.puts.append((self.save_error, r.headers.get("if-match", "")))
            if self.hold:
                self.held.append(route)
                self.hold = False
                return None
            if self.save_delay:
                self.s.pg.wait_for_timeout(self.save_delay * 1000)
        if self.save_error and (saves or (r.method == "POST" and "/api/files?" in r.url)):
            return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        return route.continue_()

    def shell(self):
        return self.s.snapshot("shell") or {}

    def page(self):
        return self.shell().get("page")

    def text(self):
        return self.s.snapshot("text") or ""

    def saved(self):
        return self.shell().get("saved") == "saved" and not self.s.snapshot("dirty")

    def get(self, path):
        r = self.s.ctx.request.get(self.s.base + path)
        assert r.status == 200, f"{path}: {r.status}"
        return r

    def bytes(self, fid=None):
        return self.get(f"/api/files/{fid or self.fid}").body()

    def server(self, fid=None):
        return words(self.bytes(fid))

    def copies(self):
        return [f["id"] for f in self.get("/api/files").json()["files"] if self.stem in f["name"] and "conflicted" in f["name"]]

    def type(self, text):
        r = (self.shell().get("pageRects") or [[200, 150, 800, 400]])[0]
        self.s.click_xy(r[0] + r[2] / 2, r[1] + 120)
        self.s.pg.keyboard.press("Control+End")
        self.s.pg.keyboard.type(text, delay=20)

    def typed(self, text):
        self.type(" " + text)
        self.s.need(self.s.wait_for(lambda: text in self.text(), 10), f"{text} is on the page")

    def typed_and_saved(self, text):
        self.typed(text)
        self.s.need(self.s.wait_for(lambda: text in self.server() and self.saved(), 40), f"{text} saved")

    def put_as_bob(self, old, new):
        s = self.s
        a = self.other.get(f"{s.base}/api/files/{self.fid}")
        b = self.other.put(f"{s.base}/api/files/{self.fid}", data=replaced(a.body(), old, new), headers={"If-Match": a.headers["etag"]})
        assert b.status == 200, f"bob's save: {b.status} {b.text()[:200]}"

    def notice_has(self, *parts, secs=40):
        return bool(self.s.wait_for(lambda: all(p in (self.shell().get("notice") or "") for p in parts), secs, 0.2))


def failed_save(d):
    """back, restore, guest."""
    s, how = d.s, "back" if d.case == "back" else "restore"
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error = True
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a save failed")
        d.put_as_bob("ADAONE", "BOBNEW")
        s.need("BOBNEW" in d.server(), "bob's words are the file")
    s.click_text("save-icon")
    rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
    assert s.wait_for(rows, 20, 0.2), "no older version in the panel"
    kept = d.get(f"/api/files/{d.fid}/versions").json()
    kept = kept["versions"] if isinstance(kept, dict) else kept
    oldest = f"history:row-{kept[-1]['v']}"
    s.click_text(oldest if oldest in rows() else rows()[-1])
    assert s.wait_for(lambda: d.page() == "older" and "ADATWO" not in d.text(), 20, 0.2), "the older version never showed"
    s.click_text("history:close" if how == "back" else "history:restore")
    s.pg.wait_for_timeout(2000)
    d.res["waiting work still counts as unsaved"] = d.shell().get("saved") != "saved"
    d.save_error = False
    d.res["she is told"] = d.notice_has(f'{d.stem}.docx" was restored' if how == "restore" else "Someone else changed", "(conflicted copy)", *(["in your own files"] if d.case == "guest" else []), secs=60)
    s.shot(f"{d.case}-told")
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "ADATWO" in d.server(d.copies()[0])
    d.res["then saved"] = bool(s.wait_for(d.saved, 20))
    s.pg.wait_for_timeout(5000)
    t = d.server()
    d.res["newer file untouched"] = "ADATWO" not in t and ("BOBNEW" not in t if how == "restore" else "BOBNEW" in t)
    d.res["page shows the right one"] = d.page() == "live" and ("ADATWO" in d.text()) == (how != "restore") and "BOBNEW" not in d.text()
    # Work goes on: the next edit is saved without another copy.
    d.type(" AFTER")
    where = d.fid if how == "restore" else d.copies()[0]
    d.res["next edit saved"] = bool(s.wait_for(lambda: "AFTER" in d.server(where), 40)) and len(d.copies()) == 1
    print(f"  file={t!r} puts={d.puts}", flush=True)


def send(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("FIRST")
        d.cut = True
        d.typed("KEPT")
        s.need(s.wait_for(lambda: d.shell().get("saved") == "offline", 20), "offline")
        s.pg.close(run_before_unload=False)
        d.cut = False
        d.put_as_bob("FIRST", "BOBNEW")
        d.open(d.fid)
        s.need(s.wait_for(lambda: d.shell().get("unsent") and "BOBNEW" in d.text(), 30), "the bar, over bob's version")
        d.hold = True
        d.typed("TYPED")
        s.need(s.wait_for(lambda: d.held, 20, 0.2), "a save is on its way")
    n = len(d.puts)
    s.click_text("save:unsent-send")
    s.pg.wait_for_timeout(1500)
    d.res["Send waits"] = "TYPED" in d.text() and len(d.puts) == n
    d.held[0].continue_()
    d.res["she is told"] = d.notice_has("Someone else changed", "(conflicted copy)")
    s.shot("send-told")
    t = d.server()
    d.res["the file keeps the newer words"] = "BOBNEW" in t and "TYPED" in t and "KEPT" not in t
    d.res["one copy, with the kept words"] = len(d.copies()) == 1 and "KEPT" in d.server(d.copies()[0])
    d.res["saved"] = bool(s.wait_for(d.saved, 20))
    d.open(d.fid)
    assert s.wait_for(lambda: d.page() == "live" and "TYPED" in d.text(), 30), "the file did not open again"
    s.pg.wait_for_timeout(5000)
    d.res["not offered again"] = not d.shell().get("unsent")


def unreadable(d):
    """cut, text, locked."""
    s, kind = d.s, d.case
    with s.setup():
        d.typed_and_saved("WHOLE")
        if kind == "locked":  # the engine itself saves it with a password
            before = d.bytes()
            s.hook("file.save", password="pw")
            s.need(s.wait_for(lambda: d.bytes() != before and d.bytes()[:2] != b"PK", 30), "the file is locked now")
            data = d.bytes()
        else:
            data = d.bytes()[: len(d.bytes()) // 2] if kind == "cut" else b"Just some notes, not a Word document at all.\n"
        r = s.ctx.request.post(s.base + f"/api/files?folder=ada&name={d.stem}-{kind}.docx&as_is=1", data=data)
        s.need(r.status == 201, "uploaded", (r.status, r.text()[:200]))
        fid = r.json()["id"]
        s.need(d.bytes(fid) == data, "the server holds the test file")
    d.open(fid)
    if kind == "locked":
        s.pg.wait_for_timeout(3000)
        s.shot("locked-question")
        s.key("Escape")
    why = "it needs its password" if kind == "locked" else "the file is damaged"
    d.res["it says why"] = d.notice_has("Couldn't open the document", why, secs=20)
    s.shot(f"{kind}-why")
    n = len(d.puts)
    d.type("GONE")
    s.pg.wait_for_timeout(8000)
    d.res["nothing can be typed"] = "gone" not in d.text().lower() and d.page() == "not opened"
    s.key("ctrl+s")
    s.pg.wait_for_timeout(3000)
    d.res["the file is untouched"] = d.bytes(fid) == data and len(d.puts) == n
    d.res["it still says why"] = d.notice_has("Couldn't open the document", why, secs=2)


def fast(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("START")
    d.save_delay = 3
    before = len(d.puts)
    for i in range(8):
        s.pg.keyboard.type(f" word{i}", delay=30)
        s.pg.wait_for_timeout(2300)
    d.save_delay = 0
    d.res["all of it saved"] = bool(s.wait_for(lambda: "word7" in d.server() and d.saved(), 40))
    d.res["saved while typing"] = len(d.puts) - before >= 3
    d.res["no needless copy"] = d.copies() == []
    # Smoke: click into the page and wheel; it still answers.
    r = d.shell()["pageRects"][0]
    s.click_xy(r[0] + r[2] / 2, r[1] + 120)
    subprocess.run(["xdotool", "click", "--repeat", "5", "5"])
    s.pg.wait_for_timeout(800)
    d.res["smoke: the page scrolls"] = d.shell()["pageRects"][0][1] < r[1]


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in(*(("bob", PASSWORDS["bob"]) if case == "guest" else ("ada",)))
                    d = Doc(s, case)
                res = d.res
                {"send": send, "cut": unreadable, "text": unreadable, "locked": unreadable, "fast": fast}.get(case, failed_save)(d)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
