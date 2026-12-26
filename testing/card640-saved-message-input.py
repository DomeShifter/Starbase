#!/usr/bin/env python3
"""Card 640, real input: the text beside a file's name is the same in Docs, Sheets and Slides and tells the true time.
Every case runs in each app. WANTED:
  old      : a file last saved days ago is opened: its date, not "just now"; pointing at it gives the exact time.
             (The runner sets the file's time on its own test server: old=DOC,SHEET,SLIDES with ada's file ids, saved
             9 days ago. Without it the case is not run.)
  people   : ada types: "Saved just now", "by you". Bob opens it: the same time, "by" and her name. He changes it:
             "by you" for him. Two hours on (his clock), opening it says "2 h ago".
  network  : the network goes and something is typed: "Offline" with advice and no Retry. It comes back: gone by
             itself within seconds, and the words are on the server.
  lineopen : only the browser says that the network is gone, the open line still looks open (Sheets, Chromium): "Offline".
  idle     : the network goes and comes back with nothing typed: nothing stays behind.
  failed   : the server answers saves with an error: "Can't save" and why; Retry (Docs, Slides) saves at once.
  signedout: signed out, then typing: "Signed out" and what to do; signed in again it saves by itself.
  bin      : the file goes to the Bin while it is open, then typing: "Can't save", and that it is in the Bin. Restored:
             Docs and Slides say to load the page again. Sheets: its owner's page goes on by itself, also when the file
             came back while the line was down; bob's page, which lost the file, says to load the page again.
  readers  : a viewer sees "View only", a commenter "Comment only" (Sheets, Slides: "View only"), with the last save's time and person.
  behind   : this computer's clock is an hour behind the server's: "Saved just now".
Run through the browser kit (SBK_BASE / SBK_BROWSER); args: [browser] [case,case] [apps=docs,sheets] [old=..] [w=1200] [dark]."""
import datetime, json, os, secrets, sys, time, traceback, urllib.parse

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, SetupError  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["old", "people", "network", "lineopen", "idle", "failed", "signedout", "bin", "readers", "behind"]
J = {"content-type": "application/json"}
PW = {"ada": "adapassword", "bob": "bobspassword"}
KIND = {"docs": "doc", "sheets": "sheet", "slides": "slides"}
PATH = {"docs": "/docs/", "sheets": "/", "slides": "/slides/"}
CLOCK = "(()=>{const D=Date,by=%d;class M extends D{constructor(...a){a.length?super(...a):super(D.now()+by)}static now(){return D.now()+by}};window.Date=M})()"
LINES = "(()=>{const W=WebSocket;window.__lines=[];window.WebSocket=class extends W{constructor(...a){super(...a);this.__at=performance.now();__lines.push(this)}}})()"


class Skip(Exception):
    """This case has nothing to compare here, and why."""


class File:
    """One file, ada's, and a tab it is open in."""

    def __init__(self, s, app, fid=None):
        self.s, self.app = s, app
        self.ada = s.pw.request.new_context()
        self.login(self.ada, "ada")
        self.fid = fid
        if not fid:
            tag = secrets.token_hex(4)
            r = self.ada.post(f"{s.base}/api/new?kind={KIND[app]}&name=s640-{app}-{tag}&folder=&token={tag}")
            s.need(r.status == 201, "file made", (r.status, r.text()[:200]))
            self.fid = r.json()["id"]

    def login(self, ctx, who):
        r = ctx.post(self.s.base + "/api/login", data=json.dumps({"username": who, "password": PW[who]}), headers=J)
        self.s.need(r.status == 200, f"{who} signed in", r.status)

    def share(self, role):
        r = self.ada.post(f"{self.s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers=J)
        self.s.need(r.status == 200, "shared", (r.status, r.text()[:200]))

    def open(self, who="ada", clock_ms=0):
        s = self.s
        s.ctx.clear_cookies()
        s.sign_in(who)
        s.pg.close()
        s.pg = s.ctx.new_page()
        if s.width:
            s.pg.set_viewport_size({"width": s.width, "height": 800})
        s.pg.on("dialog", lambda d: d.accept())
        s.pg.add_init_script(LINES)
        if clock_ms:
            s.pg.add_init_script(CLOCK % clock_ms)
        s.open(self.app, path=f"{PATH[self.app]}?file={self.fid}&test")
        s.need(s.wait_for(lambda: self.chip() and "Opening" not in self.chip(), 60), "opened")
        s.pg.wait_for_timeout(2500)
        return self

    def header(self):
        st = self.s.snapshot() or {}
        return (st.get("header") or (st.get("shell") or {}).get("header") or {})

    def chip(self):
        return self.header().get("chip") or ""

    def more(self):
        return " / ".join(self.header().get("more") or [])

    def retry(self):
        t = self.s.snapshot("targets") or {}
        return "bar:retry" in t

    def type(self, word):
        s = self.s
        if self.app == "sheets":
            s.click_xy(300, 300)
            s.pg.keyboard.type(word, delay=25)
            s.pg.keyboard.press("Enter")
        elif self.app == "docs":
            r = (s.snapshot("pageRects") or [[200, 150, 800, 400]])[0]
            s.click_xy(r[0] + r[2] / 2, r[1] + 105)
            s.pg.keyboard.press("Control+Home")
            s.pg.keyboard.type(word + " ", delay=25)
        else:
            # The notes under the slide: a new slide is blank, and has no text to click into.
            s.click_xy(300, 750)  # beside the notice "shared with you", which lies over the middle
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.type(word, delay=25)
            s.pg.wait_for_timeout(300)
            s.click_xy(750, 600)

    def on_server(self, word):
        import io, zipfile
        b = self.ada.get(f"{self.s.base}/api/files/{self.fid}").body()
        if b[:2] != b"PK":
            return word.encode() in b
        z = zipfile.ZipFile(io.BytesIO(b))
        return any(word.encode() in z.read(n) for n in z.namelist())

    def gets(self, words, secs=30):
        """Waits for the text; how long it took, or None (and says what stood there)."""
        t = time.time()
        if self.s.wait_for(lambda: self.chip() == words, secs, 0.2):
            return round(time.time() - t, 1) + 0.01
        print(f"    wanted {words!r}, stands: {self.chip()!r} ({self.more()})", flush=True)
        return None

    def says(self, *parts):
        more = self.more()
        ok = all(p in more for p in parts)
        if not ok:
            print(f"    wanted {parts}, pointing at it says: {more!r}", flush=True)
        return ok

    def saved_first(self):
        w = word()
        self.type(w)
        self.s.need(self.s.wait_for(lambda: self.on_server(w), 60, 1), "a first save")
        self.s.pg.wait_for_timeout(1500)

    def restore(self, binned):
        r = self.ada.post(f"{self.s.base}/api/bin/restore?{urllib.parse.urlencode({'name': binned.json()['bin']})}")
        self.s.need(r.status < 300, "restored", (r.status, r.text()[:200]))

    def fails(self, status, body='{"error": "The disk is full"}'):
        """Only saving fails, as this tab sees it."""
        self.s.pg.route(f"**/api/files/{self.fid}*", lambda r: r.fulfill(status=status, body=body, content_type="application/json") if r.request.method == "PUT" else r.continue_())


def word():
    return "w" + secrets.token_hex(4)


def exact(at):
    d = datetime.datetime.fromtimestamp(at)
    return f"{d.day} {d:%b} {d.year}, {d:%H:%M}"


def old(s, app, res, ids):
    f = File(s, app, ids[app]).open()
    at = time.time() - 9 * 86400
    d = datetime.datetime.fromtimestamp(at)
    want = f"Saved {d.day} {d:%b}" + (f" {d.year}" if d.year != datetime.datetime.now().year else "")
    res["its date"] = bool(f.gets(want, 5))
    res["exact"] = f.says(f"Last saved {d.day} {d:%b} {d.year}, ")
    s.hover = s._locate("bar:save" if app != "sheets" else "save-icon")
    s._at(*s.hover)
    s.pg.wait_for_timeout(1500)
    s.shot(f"{s.br}-old-{app}")


def people(s, app, res, _):
    f = File(s, app)
    f.share("edit")
    f.open()
    f.type(word())
    res["just now"] = bool(f.gets("Saved just now", 40))
    s.pg.wait_for_timeout(1000)
    res["by you"] = f.says("Last saved ", " by you")
    f.open("bob")
    res["the same for bob"] = bool(f.gets("Saved just now", 5) or f.chip() == "Saved 1 min ago")
    res["by her"] = f.says("Last saved ", " by ") and "by you" not in f.more()
    f.type(word())
    s.pg.wait_for_timeout(1500)
    s.shot(f"{s.br}-people-{app}")
    res["then by him"] = bool(s.wait_for(lambda: " by you" in f.more(), 60)) and bool(f.gets("Saved just now", 40))
    f.open("bob", clock_ms=2 * 3600 * 1000 + 60_000)
    res["2 h ago"] = bool(f.gets("Saved 2 h ago", 5))


def network(s, app, res, _):
    f = File(s, app).open()
    f.saved_first()
    s.ctx.set_offline(True)
    if app == "sheets":
        # Playwright's offline leaves an open line working in Firefox (measured: the word typed "offline"
        # reached the server, so "Saved" was true). A network that is gone takes the line with it.
        s.pg.evaluate("__lines.forEach(l => l.close())")
        s.pg.wait_for_timeout(500)
    w = word()
    f.type(w)
    res["offline"] = bool(f.gets("Offline", 60))
    res["advice"] = "tab" in f.more() or "tried again" in f.more() or "browser" in f.more()
    res["no Retry"] = not f.retry()
    print("    offline:", f.more(), flush=True)
    s.shot(f"{s.br}-offline-{app}")
    s.pg.wait_for_timeout(20000)  # the pauses between tries have grown by now
    s.pg.evaluate("addEventListener('online', () => window.__back = performance.now())")
    s.ctx.set_offline(False)
    took = f.gets("Saved just now", 60)
    print(f"    back after {took} s", flush=True)
    if app == "sheets" and s.br == "firefox":
        # Firefox itself holds a new line back for some seconds after failed ones: what counts is when the page asked.
        asked = s.pg.evaluate("Math.min(...__lines.map(l => l.__at - window.__back).filter(t => t >= 0)) / 1000")
        print(f"    the page asked for a new line after {asked} s", flush=True)
        res["clears by itself, soon"] = bool(took) and asked is not None and asked < 2
    else:
        res["clears by itself, soon"] = bool(took) and took < 8
    res["saved"] = bool(s.wait_for(lambda: f.on_server(w), 20, 1))


def lineopen(s, app, res, _):
    if app != "sheets":
        raise Skip("no live line")
    if s.br == "firefox":
        raise Skip("Playwright's offline leaves the line working in Firefox: the change does reach the server")
    f = File(s, app).open()
    f.saved_first()
    s.ctx.set_offline(True)
    w = word()
    f.type(w)
    took = f.gets("Offline", 6)
    lines = s.pg.evaluate("__lines.map(l => l.readyState)")
    print(f"    after {took} s; lines {lines}; on the server: {f.on_server(w)}", flush=True)
    s.need(1 in lines, "the line still looks open: only the browser knows", lines)
    res["offline at once"] = bool(took)
    s.ctx.set_offline(False)
    res["saved after"] = bool(s.wait_for(lambda: f.on_server(w), 60, 1)) and bool(f.gets("Saved just now", 20))


def idle(s, app, res, _):
    f = File(s, app).open()
    f.saved_first()
    s.ctx.set_offline(True)
    s.pg.wait_for_timeout(25000)
    print("    without a change:", f.chip(), "|", f.more(), flush=True)
    s.ctx.set_offline(False)
    s.pg.wait_for_timeout(8000)
    res["nothing stays"] = f.chip().startswith("Saved ") and f.says("Last saved")


def failed(s, app, res, _):
    if app == "sheets":
        raise Skip("its changes go over the live line, there is no save request to fail; liveline.rs and live_tests.rs try it")
    f = File(s, app).open()
    f.saved_first()
    f.fails(507)
    w = word()
    f.type(w)
    res["can't save"] = bool(f.gets("Can't save", 60))
    res["why"] = f.says("The disk is full", "tried again")
    res["Retry"] = f.retry()
    s.shot(f"{s.br}-failed-{app}")
    s.pg.wait_for_timeout(15000)  # so that the next try of its own is far away
    s.pg.unroute(f"**/api/files/{f.fid}*")
    s.click_text("bar:retry", settle=0.1)
    took = f.gets("Saved just now", 30)
    print(f"    after Retry: {took} s", flush=True)
    res["Retry saves"] = bool(took) and took < 5 and f.on_server(w)
    res["Retry goes"] = not f.retry()


def signedout(s, app, res, _):
    f = File(s, app).open()
    f.saved_first()
    s.ctx.request.post(s.base + "/api/logout", data="{}", headers=J)
    s.ctx.clear_cookies()
    w = word()
    if app == "sheets":  # typed while the network was away; the sign-in box would come before the typing otherwise
        s.ctx.set_offline(True)
        s.pg.evaluate("__lines.forEach(l => l.close())")
    f.type(w)
    s.ctx.set_offline(False)
    res["signed out"] = bool(f.gets("Signed out", 60))
    res["advice"] = f.says("Sign in again", "Keep this tab open")
    res["no Retry"] = not f.retry()
    s.shot(f"{s.br}-signedout-{app}")
    f.login(s.ctx.request, "ada")
    res["saves by itself"] = bool(s.wait_for(lambda: f.on_server(w), 75, 1)) and bool(f.gets("Saved just now", 10))


def bin(s, app, res, _):
    f = File(s, app).open()
    f.saved_first()
    r = f.ada.delete(f"{s.base}/api/files/{f.fid}")
    s.need(r.status < 300, "in the Bin", (r.status, r.text()[:200]))
    f.type(word())
    res["can't save"] = bool(f.gets("Can't save", 60))
    res["the Bin"] = f.says("in the Bin", "Restore it")
    res["no Retry"] = not f.retry()
    s.shot(f"{s.br}-bin-{app}")
    if app != "sheets":
        s.pg.wait_for_timeout(13000)  # the page asks every 10 s what it may do: read-only from then on
        f.restore(r)
        res["restored"] = bool(f.gets("View only", 30)) and f.says("This file is back. Load this page again")
        return
    # The owner's page keeps its line. It drops, and the file comes back meanwhile: only the next joining can say so.
    s.ctx.set_offline(True)
    s.pg.evaluate("__lines.forEach(l => l.close())")
    s.pg.wait_for_timeout(500)
    f.restore(r)
    s.pg.wait_for_timeout(5000)  # the server notices where the file is every 3 s
    s.ctx.set_offline(False)
    s.need(s.wait_for(lambda: s.pg.evaluate("__lines.at(-1).readyState") == 1, 60), "joined again")
    s.pg.wait_for_timeout(1500)
    res["restored while away"] = bool(f.gets("Saved just now", 30))
    # Bob's page loses the file.
    f.share("edit")
    f.open("bob")
    res["bob"] = f.chip().startswith("Saved ")
    r = f.ada.delete(f"{s.base}/api/files/{f.fid}")
    s.need(r.status < 300, "in the Bin again", (r.status, r.text()[:200]))
    res["bob: gone"] = bool(f.gets("Can't save", 60)) and f.says("in the Bin", "Restore it")
    f.restore(r)
    res["bob: back"] = bool(f.gets("View only", 30)) and f.says("This file is back. Load this page again")
    s.shot(f"{s.br}-back-{app}")


def readers(s, app, res, _):
    f = File(s, app)
    f.share("edit")
    f.open()
    f.saved_first()
    for role, words, what in (("view", "View only", "You can read this file"), ("comment", "Comment only", "You can comment on this file")):
        if role == "comment" and app != "docs":  # only Docs has commenting without changing: a commenter just reads elsewhere
            words, what = "View only", "You can read this file"
        f.share(role)
        f.open("bob")
        res[role] = bool(f.gets(words, 10)) and f.says(what, "Last saved ", " by ")
        s.shot(f"{s.br}-{role}-{app}")


def behind(s, app, res, _):
    f = File(s, app).open()
    f.saved_first()
    f.open(clock_ms=-3600 * 1000)
    res["just now"] = bool(f.gets("Saved just now", 5))


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    opt = dict(x.split("=", 1) for x in pos if "=" in x)
    plain = [x for x in pos if "=" not in x and x != "dark"]
    br = plain.pop(0) if plain and plain[0] in ("chromium", "firefox") else os.environ.get("SBK_BROWSER", "chromium")
    apps = opt.get("apps", "docs,sheets,slides").split(",")
    ids = dict(zip(("docs", "sheets", "slides"), opt.get("old", "").split(","))) if opt.get("old") else None
    fails = blind = compared = 0
    for case in plain[0].split(",") if plain else CASES:
        if case == "old" and not ids:
            print("NOT RUN: old (no old=DOC,SHEET,SLIDES)", flush=True)
            continue
        for app in apps:
            res = {}
            try:
                with Session(br, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark" if "dark" in pos else "light") as s:
                    s.width = int(opt.get("w", 0))
                    globals()[case](s, app, res, ids)
            except Skip as e:
                print(f"SKIPPED: [{br}] {case} {app}: {e}", flush=True)
                continue
            except Exception as e:
                traceback.print_exc()
                res["error"] = False
                print(f"  [{br}] {case} {app}: {type(e).__name__}: {str(e)[:300]}", flush=True)
            except SetupError as e:
                blind += 1
                print(f"INVALID: [{br}] {case} {app}: {str(e)[:300]}", flush=True)
                Session._open = False
                continue
            ok = bool(res) and all(res.values())
            compared += 1
            print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {app} {res}", flush=True)
            fails += not ok
    sys.exit(1 if fails else 3 if blind or not compared else 0)


if __name__ == "__main__":
    main()
