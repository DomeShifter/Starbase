#!/usr/bin/env python3
"""Card 417 real input: Slides never puts older unsaved work over a newer file, and never drops typing.
ada types in a real browser; bob saves through the API; failed, slow and cut requests are made by the script.
  open / back / restore : ada's save fails, bob saves, ada opens Version history (and goes back from the
      oldest version, or restores it), then saves work again. WANTED: bob's file (or the restored one) stays,
      ada's words are in a "(conflicted copy)", and she is told.
  own : the same as restore, by bob, who was given just the file (ada saves the newer one); the copy cannot go
      beside it. WANTED: it is in his own files, and he is told where.
  signout : after a Restore the copy fails and the file's read answers "signed out" once: said, and read again.
  refused : one save is answered 403. WANTED: said, not sent again by itself, still unsaved; the next edit goes.
      (card 349) An earlier message still leaves the title row after 20 s.
  inflight : her save is on its way when she restores, and is answered before the Restore is. WANTED: no word of
      "someone else"; one copy, called hers from before the Restore.
  viewer / missing : ordinary openings, by someone who may only view, and of a file that is gone.
  cut / slow : back from an older version while the current file gets no answer (or a late one): typing does
      nothing and says so, a message shows, the newest file comes back by itself and can then be edited.
  moving : the folder moves while she types: the words are on the server once it ends, never "saved" before.
  moved : (card 349) ada moves the open file to another folder in Drive, in a second tab; bob saves, then she types.
      WANTED: her copy is in the NEW folder, beside the file, under the usual name; nothing is left in the old one.
  movedsaved : as moved, with a save of hers between the move and bob's.
  restoremoved : (card 349) as restore, and the file was moved to another folder while the save kept failing. WANTED:
      the copy is in the NEW folder.
  undone : (card 349) as inflight, but bob changed the file and the Restore fails. WANTED: no copy before that is
      known, never "was restored"; bob's words stay the file, hers are one copy.
  lostanswer : (card 349) as inflight, but the Restore is done on the server and its answer is cut off. WANTED: one
      copy with her words, the restored file stays.
  undotyped / undofails : (card 349) Undo of a Restore while she types on, its answer held back; then done, or refused.
      WANTED: no copy before it is known. Done: the file is as before the Restore and her words are one copy.
      Refused: her words are saved in the file, no copy.
  waits : (card 349) nobody touches the page while a save keeps failing, and after a Restore the copy does.
      WANTED: each is tried again 14 to 18 s after the last try, never at once and never sooner.
  leaving : (card 349) closing the tab. WANTED: the browser asks first with a failed save and with a refused one
      (403), and does not ask once everything is saved.
  cutsave : (card 349) a save is stored but its answer never comes. WANTED (until card 402): one copy, not two, and
      no word lost.
  loginpage : (card 349) something before the server answers a save with its own page (200). WANTED: it is not called
      saved, it says why, and the words are saved in the file as soon as the server answers again.
  fast : typing on while each save takes 3 s: everything is saved and there is no conflicted copy.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, subprocess, sys, time, traceback, urllib.parse, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["open", "back", "restore", "own", "signout", "refused", "inflight", "viewer", "missing", "cut", "slow", "moving", "moved", "movedsaved", "restoremoved", "undone", "lostanswer", "undotyped", "undofails", "waits", "leaving", "cutsave", "loginpage", "fast"]
PASSWORDS = {"ada": "adapassword", "bob": "bobspassword"}
J = {"content-type": "application/json"}
MOVING = "\u201cTeam\u201d is being moved. Try again when it has finished."  # the server's words (place.rs, moving_text)
_api = {}  # one sign-in per person: the server limits them


def q(x):
    return urllib.parse.quote(x, safe="")


def words(b):
    """The words on the slides of a .pptx (raises when it is not one: never an empty answer)."""
    z = zipfile.ZipFile(io.BytesIO(b))
    names = sorted(n for n in z.namelist() if re.fullmatch(r"ppt/slides/slide\d+\.xml", n))
    assert names, "no slides in the file"
    return " | ".join(html.unescape("".join(re.findall(r"<a:t(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


def replaced(b, old, new, only=".xml"):
    src, out, hits = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO(), 0
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename.endswith(only):
                hits += d.count(old.encode())
                d = d.replace(old.encode(), new.encode())
            z.writestr(i, d)
    assert hits, f"{old!r} is not in the file"
    return out.getvalue()


def titled(b):
    """A blank presentation has no text box to type in: this puts one with TITLE on its slide, as high as
    its text (typing makes a higher one shrink, and the next double-click would miss it)."""
    box = """<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>TITLE</a:t></a:r></a:p></p:txBody></p:sp></p:spTree>"""
    return replaced(b, "</p:spTree>", box, only="ppt/slides/slide1.xml")


class Deck:
    """One presentation, its page, and what the page's requests meet on their way. The page is ada's
    (`own`: bob's); the other one of the two saves through the API."""

    def __init__(self, s, case):
        self.other = "ada" if case == "own" else "bob"
        self.s, self.case, self.res = s, case, {}
        self.save_error = False      # the server answers 500 to saves
        self.save_delay = 0          # seconds before a save goes on
        self.reads = None            # what the next read of the file meets: "cut" / "slow"
        self.refuse = False          # the server answers 403 to saves
        self.holds_saves = True      # `hold` keeps saves too, not only the Restore's answer
        self.cut_answer = False      # the next save is stored, but its answer is cut off
        self.login = False           # a sign-in page answers saves with 200
        self.times = {"save": [], "copy": []}  # when each save, and each try to make a copy, reached the network
        self.codes = []              # what the server really answered to saves
        self.hold = None             # [] : saves and the Restore's answer are kept here until let go
        self.held, self.moving, self.refused, self.puts, self.gets = [], False, 0, [], 0
        self.stem = f"c417-{case}-{secrets.token_hex(3)}"
        ada = self.api("ada") if case in ("own", "viewer") else s.ctx.request

        def ask(what, method, path, **kw):
            r = ada.fetch(s.base + path, method=method, **kw)
            s.need(r.status < 300, what, (r.status, r.text()[:200]))
            return r

        blank = ask("blank made", "POST", f"/api/new?kind=slides&name={self.stem}-blank&folder=&token={self.stem}").json()["id"]
        data = titled(ask("blank read", "GET", f"/api/files/{blank}").body())
        folder = ""
        if case == "own":
            folder = f"ada/{self.stem}-team"
            ask("folder made", "POST", f"/api/folders?path=ada&name={self.stem}-team")
        if case in ("moved", "movedsaved", "restoremoved"):
            folder = f"ada/{self.stem}-old"
            for f in ("old", "new"):
                ask(f"{f} folder made", "POST", f"/api/folders?path=ada&name={self.stem}-{f}")
        self.fid = ask("presentation made", "POST", f"/api/files?folder={q(folder)}&name={self.stem}.pptx", data=data).json()["id"]
        ask("shared with bob", "POST", f"/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": "view" if case == "viewer" else "edit"}}), headers=J)
        s.pg.on("response", lambda r: self.codes.append(r.status) if r.request.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url) else None)
        s.pg.route("**/api/files**", self.meet)
        s.open("slides", path=f"/slides/?file={self.fid}&test")
        s.need(s.wait_for(lambda: self.shell().get("serverName") and self.dump(), 40), "opened")
        s.pg.wait_for_timeout(2000)

    def meet(self, route):
        r = route.request
        mine = r.url.split("?")[0].endswith(f"/api/files/{self.fid}")
        self.gets += r.method == "GET" and mine
        if r.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url):
            self.puts.append((self.save_error, r.headers.get("if-match", "")))
            self.times["save"].append(time.monotonic())
            if self.cut_answer:
                self.cut_answer = False
                self.codes.append(route.fetch().status)
                return route.abort()
            if self.login:
                return route.fulfill(status=200, body="<html>Sign in</html>", headers={"content-type": "text/html"})
            if self.save_error:
                return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
            if self.refuse:
                return route.fulfill(status=403, body='{"error":"You can only view that."}', headers=J)
            if self.hold is not None and self.holds_saves:
                self.hold.append(("save", route, None))
                return None
            if self.moving:
                self.refused += 1
                return route.fulfill(status=409, body=json.dumps({"error": MOVING}), headers=J)
            if self.save_delay:
                self.s.pg.wait_for_timeout(self.save_delay * 1000)
        elif r.method == "POST" and "/api/files?" in r.url and self.save_error and self.case != "restoremoved":  # there the copy goes before the file is read again
            self.times["copy"].append(time.monotonic())
            return route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        elif r.method == "POST" and r.url.split("?")[0].endswith("/restore") and self.hold is not None:
            self.hold.append(("restore", route, None if self.case in ("undone", "undofails") else route.fetch()))
            return None
        elif r.method == "GET" and mine and self.reads:
            how, self.reads = self.reads, None
            if how == "signout":
                return route.fulfill(status=401, body='{"error":"sign in"}', headers=J)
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
        return [f["id"] for f in self.copy_rows()]

    def copy_rows(self):
        return [f for f in self.get("/api/files").json()["files"] if self.stem in f["name"] and "conflicted" in f["name"]]

    def edit(self):
        self.s.pg.mouse.dblclick(758, 282)
        self.s.pg.wait_for_timeout(500)
        self.s.pg.keyboard.press("Control+End")

    def type(self, text):
        self.edit()
        self.s.pg.keyboard.type(text, delay=20)
        self.s.pg.wait_for_timeout(300)
        self.s.pg.keyboard.press("Escape")
        self.s.need(self.s.wait_for(lambda: text in self.dump(), 5, 0.2), f"{text} typed on the slide")

    def api(self, who):
        """Someone without a page (signed in anew for each browser session: it is closed with it)."""
        if _api.get(who, (None,))[0] is not self.s:
            r = self.s.pw.request.new_context(storage_state=_api[who][2]) if who in _api else self.s.pw.request.new_context()
            if who not in _api:
                a = r.post(self.s.base + "/api/login", data=json.dumps({"username": who, "password": PASSWORDS[who]}), headers=J)
                assert a.status == 200, f"{who}'s sign-in: {a.status}"
            _api[who] = (self.s, r, r.storage_state())
        return _api[who][1]

    def put_by_other(self, old, new):
        r, url = self.api(self.other), f"{self.s.base}/api/files/{self.fid}"
        a = r.get(url)
        b = r.put(url, data=replaced(a.body(), old, new), headers={"If-Match": a.headers["etag"]})
        assert b.status == 200, f"{self.other}'s save: {b.status} {b.text()[:200]}"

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

    def said(self):
        """The title row's message, and the save icon's own words (a failed save's are only there)."""
        sh = self.shell()
        return f"{sh.get('notice') or ''} / {sh.get('saved') or ''}"

    def notice_has(self, *parts, secs=40):
        return bool(self.s.wait_for(lambda: all(p in self.said() for p in parts), secs, 0.2))


def failed_save(d):
    """open, back, restore, own, signout, restoremoved."""
    s, how = d.s, d.case
    restored = how in ("restore", "own", "signout", "restoremoved")
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error = True
        d.type("ADATWO")
        s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a save failed")
        d.put_by_other("ADAONE", "BOBNEW")
        s.need("BOBNEW" in d.server(), "the other's words are the file")
        if how == "restoremoved":
            new = f"ada/{d.stem}-new"
            r = s.ctx.request.post(f"{s.base}/api/files/{d.fid}/move?folder={q(new)}")
            s.need(r.status < 300, "file moved", (r.status, r.text()[:200]))
            at = d.get(f"/api/files/{d.fid}").headers.get("x-folder", "").strip('"')
            s.need(at == new and d.copies() == [], "it is in the new folder, and there is no copy yet", at)
    s.click_text("save-icon")
    if how != "open":
        d.pick_oldest("ADATWO")
        if how == "signout":  # met by the read after the Restore
            d.reads = "signout"
        s.click_text("history:close" if how == "back" else "history:restore")
    if how == "signout":
        d.res["signed out is said"] = d.notice_has("you're signed out", secs=15)
        d.res["and the file is read again"] = bool(s.wait_for(lambda: d.page() == "live", 15, 0.2))
    s.pg.wait_for_timeout(2000)
    if how != "restoremoved":  # there the copy is made already
        d.res["waiting work still counts as unsaved"] = d.shell().get("saved") != "saved"
    d.save_error = False
    kept = f'{d.stem}.pptx" was restored' if restored else "Someone else changed"
    d.res["she is told"] = d.notice_has(kept, "(conflicted copy)", *(["in your own files"] if how == "own" else []))
    print("  told:", d.said(), flush=True)
    s.shot(f"{how}-told")
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "ADATWO" in d.server(d.copies()[0])
    if how == "restoremoved":
        d.res["the copy is in the new folder"] = [(f["name"], f["folder"]) for f in d.copy_rows()] == [(f"{d.stem} (conflicted copy).pptx", new)]
        print("  copies:", [(f["name"], f["folder"]) for f in d.copy_rows()], flush=True)
    if how == "own":
        d.res["in his own files"] = [f["folder"] for f in d.copy_rows()] == ["bob"]
    d.res["then saved"] = bool(s.wait_for(d.saved, 20))
    s.pg.wait_for_timeout(17000)  # past one more retry time
    t = d.server()
    d.res["newer file untouched"] = "ADATWO" not in t and ("BOBNEW" not in t if restored else "BOBNEW" in t)
    d.res["page shows the right one"] = ("ADATWO" in d.dump()) == (not restored) and "BOBNEW" not in d.dump()
    # Work goes on: the next edit is saved without another copy.
    if d.shell().get("historyOpen"):
        s.click_text("history:close")
    d.type("AFTER")
    where = d.fid if restored else d.copies()[0]
    d.res["next edit saved"] = bool(s.wait_for(lambda: "AFTER" in d.server(where), 40)) and len(d.copies()) == 1
    print(f"  file={t!r} puts={d.puts}", flush=True)


def slow_way_back(d):
    """cut, slow."""
    s = d.s
    with s.setup():
        d.typed_and_saved("FIRST")
        d.put_by_other("FIRST", "NEWEST")
        s.open("slides", path=f"/slides/?file={d.fid}&test")
        s.need(s.wait_for(lambda: "NEWEST" in d.dump(), 40), "newest file on the page")
        s.click_text("save-icon")
        d.pick_oldest("NEWEST")
    d.reads, gets = d.case, d.gets
    s.click_text("history:close")
    assert s.wait_for(lambda: d.reads is None, 10, 0.1), "the page never read the current file"
    if d.case == "cut":  # read again after 5 s
        d.res["a plain message"] = d.notice_has("Couldn't reach the server", secs=3)
        s.shot("cut-message")
    d.edit()
    s.pg.keyboard.type("EDIT", delay=20)
    d.res["nothing can be typed meanwhile"] = d.page() == "returning" and "EDIT" not in d.dump()
    d.res["and that is said"] = d.notice_has("isn't open yet", secs=3)
    if d.case != "cut":
        d.res["a plain message"] = d.notice_has("slow to answer", secs=15)
        s.shot(f"{d.case}-message")
        s.pg.wait_for_timeout(25000)  # however long it takes, it is not asked twice
        d.res["asked once"] = len(d.held) == 1 and d.gets == gets + 1
        for r in d.held:
            r.continue_()
    d.res["the newest file comes back"] = bool(s.wait_for(lambda: d.page() == "live" and "NEWEST" in d.dump(), 20, 0.2))
    d.res["nothing was saved meanwhile"] = "NEWEST" in d.server() and "EDIT" not in d.server()
    s.hook("slide.new")
    before = len(d.puts)
    d.res["then editing works"] = bool(s.wait_for(lambda: len(d.puts) > before and d.saved(), 30)) and d.server().count("|") == 1 and "NEWEST" in d.server()
    d.res["no copy"] = d.copies() == []


def refused(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("BEFORE")
    d.refuse = True
    d.type("ONE")
    d.res["said"] = d.notice_has("Not saved (You can only view that.).", secs=20)
    s.shot("refused")
    n = len(d.puts)
    s.pg.wait_for_timeout(17000)  # past the retry time of other failures
    d.res["not sent again by itself"] = len(d.puts) == n
    d.res["still unsaved"] = "ONE" in d.dump() and "ONE" not in d.server() and d.shell().get("saved") != "saved"
    d.refuse = False
    d.type("TWO")
    d.res["the next edit is saved"] = bool(s.wait_for(lambda: "TWO" in d.server() and d.saved(), 40))
    d.res["no copy"] = d.copies() == []
    # A message shown just before a refused save goes by itself, though nothing else happens on the page.
    with s.setup():
        d.put_by_other("BEFORE", "BOBNEW")
        d.type("THREE")
        s.need(d.notice_has("Someone else changed"), "a message is shown", d.said())
        shown = time.monotonic()
        s.need(s.wait_for(d.saved, 10, 0.2), "the copy is open, saved")
        d.refuse = True
        d.type("FOUR")
        s.need(d.notice_has("Not saved (You can only view that.).", secs=12), "the next save is refused", d.said())
        s.need("Someone else changed" in (d.shell().get("notice") or ""), "the earlier message is still there")
    gone = s.wait_for(lambda: not d.shell().get("notice"), 30, 0.2)
    took = time.monotonic() - shown
    print(f"  the message left after {took:.1f} s", flush=True)
    d.res["the earlier message goes after 20 s"] = bool(gone) and 17 <= took <= 24


def gaps(times):
    return [round(b - a, 1) for a, b in zip(times, times[1:])]


def waits(d):
    s = d.s
    right = lambda g: len(g) >= 2 and all(14 <= x <= 18 for x in g)  # noqa: E731
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error = True
        d.type("ADATWO")
        s.need(s.wait_for(lambda: d.times["save"], 20, 0.1), "a save failed")
        # Leaving the text box can count as one more edit, saved on its own: counted from the last of those.
        s.pg.wait_for_timeout(6000)
        d.times["save"][:] = d.times["save"][-1:]
    s.wait_for(lambda: len(d.times["save"]) >= 4, 60, 0.1)
    d.res["a failed save is tried again every 15 s"] = right(gaps(d.times["save"]))
    print("  between saves:", gaps(d.times["save"]), flush=True)
    d.res["still unsaved"] = d.shell().get("saved") != "saved" and "ADATWO" not in d.server()
    s.click_text("save-icon")
    d.pick_oldest("ADATWO")
    s.click_text("history:restore")
    assert s.wait_for(lambda: d.times["copy"], 20, 0.1), "no copy was tried after the Restore"
    n = len(d.times["save"])
    s.wait_for(lambda: len(d.times["copy"]) >= 4, 60, 0.1)
    d.res["a failed copy is tried again every 15 s"] = right(gaps(d.times["copy"]))
    print("  between copies:", gaps(d.times["copy"]), flush=True)
    d.res["the old work is never sent as a save again"] = len(d.times["save"]) == n
    d.save_error = False
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1 and d.saved(), 25)) and "ADATWO" in d.server(d.copies()[0])
    d.res["the restored file stays"] = "ADATWO" not in d.server() and "ADATWO" not in d.dump()


def leaving(d):
    s, asked = d.s, []

    def answer(dialog):  # stay on the page
        asked.append(dialog.type)
        dialog.dismiss()

    def close():
        """Closes the tab as a person does; whether the browser asked first."""
        n = len(asked)
        s.pg.close(run_before_unload=True)
        for _ in range(20):
            if len(asked) > n or s.pg.is_closed():
                break
            try:
                s.pg.wait_for_timeout(200)
            except Exception:  # it closed while we waited
                assert s.pg.is_closed()
        return asked[n:] == ["beforeunload"]

    with s.setup():
        s.pg.on("dialog", answer)
        d.typed_and_saved("BEFORE")
        d.save_error = True
        d.type("ONE")
        s.need(d.notice_has("Not saved (disk full)", secs=20), "a save failed", d.said())
    d.res["asks with a failed save"] = close() and not s.pg.is_closed()
    d.save_error, d.refuse = False, True
    d.type("TWO")
    assert d.notice_has("Not saved (You can only view that.).", secs=20), f"the save was not refused: {d.said()}"
    d.res["asks with a refused save"] = close() and not s.pg.is_closed()
    d.refuse = False
    d.type("THREE")
    d.res["all of it saved"] = bool(s.wait_for(lambda: all(w in d.server() for w in ("ONE", "TWO", "THREE")) and d.saved(), 40))
    d.res["no copy"] = d.copies() == []
    s.shot("leaving")
    d.res["does not ask when all is saved"] = not close() and s.pg.is_closed()


def cutsave(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.codes, d.cut_answer = [], True
        d.type("ADATWO")
        s.need(s.wait_for(lambda: d.codes, 20, 0.2) and d.codes[0] == 200, "the save was stored, its answer cut", d.codes)
        s.need("ADATWO" in d.server(), "her words are in the file")
    d.res["said"] = d.notice_has("couldn't reach the server", secs=10)
    d.res["one copy"] = bool(s.wait_for(lambda: d.copies() and d.saved(), 40))
    s.shot("cutsave")
    s.pg.wait_for_timeout(17000)  # past one more retry time
    d.res["and not two"] = len(d.copies()) == 1
    d.res["her words are in both"] = "ADATWO" in d.server() and "ADATWO" in d.server(d.copies()[0])
    d.type("AFTER")
    d.res["the next edit is saved, no other copy"] = bool(s.wait_for(lambda: "AFTER" in d.server(d.copies()[0]) and d.saved(), 40)) and len(d.copies()) == 1
    print(f"  answers={d.codes} said={d.said()!r}", flush=True)


def loginpage(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.login, d.times["save"] = True, []
        d.type("ADATWO")
        s.need(s.wait_for(lambda: d.times["save"], 20, 0.1), "the save was answered with a page")
    d.res["said that it isn't saved, and why"] = d.notice_has("Not saved: something other than Starbase answered. Sign in on the home screen in another tab", secs=10)
    print("  told:", d.said(), flush=True)
    s.shot("loginpage")
    never = True
    for _ in range(80):
        never &= not d.saved()
        s.pg.wait_for_timeout(200)
    d.res["never called saved, tried again"] = never and len(d.times["save"]) >= 2
    d.res["not on the server"] = "ADATWO" not in d.server()
    d.login = False
    d.res["then saved by itself in the file"] = bool(s.wait_for(lambda: "ADATWO" in d.server() and d.saved(), 40))
    d.res["no copy"] = d.copies() == []


def inflight(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.hold = []
        d.type("ADATWO")
        s.need(s.wait_for(lambda: [h[0] for h in d.hold] == ["save"], 20, 0.2), "a save is on its way")
        s.click_text("save-icon")
        d.pick_oldest("ADATWO")
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: [h[0] for h in d.hold] == ["save", "restore"], 20, 0.2), "the Restore is made, its answer on its way")
        s.need("ADAONE" not in d.server(), "restored on the server")
    (_, save, _), (_, restore, answer) = d.hold
    d.hold = None
    save.continue_()  # the server: changed elsewhere
    s.pg.wait_for_timeout(3000)
    d.res["nobody is blamed, no copy yet"] = "Someone else" not in d.said() and d.copies() == []
    d.res["still unsaved"] = d.shell().get("saved") != "saved"
    restore.fulfill(response=answer)
    d.res["she is told"] = d.notice_has(f'{d.stem}.pptx" was restored', "(conflicted copy)")
    s.shot("inflight-told")
    s.pg.wait_for_timeout(17000)
    d.res["one copy, with her words"] = len(d.copies()) == 1 and "ADATWO" in d.server(d.copies()[0])
    d.res["the restored file stays"] = "ADATWO" not in d.server() and "ADATWO" not in d.dump() and d.saved()


def undone(d):
    """undone, lostanswer."""
    s, bobs = d.s, d.case == "undone"
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.hold = []
        d.type("ADATWO")
        s.need(s.wait_for(lambda: [h[0] for h in d.hold] == ["save"], 20, 0.2), "a save is on its way")
        if bobs:
            d.put_by_other("ADAONE", "BOBNEW")
        s.click_text("save-icon")
        d.pick_oldest("ADATWO")
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: [h[0] for h in d.hold] == ["save", "restore"], 20, 0.2), "the Restore was asked for, its answer waits")
        s.need("ADAONE" not in d.server() and ("BOBNEW" in d.server()) == bobs, "the file on the server is as wanted", d.server())
    (_, save, _), (_, restore, _) = d.hold
    d.hold = None
    save.continue_()  # the server: changed elsewhere
    s.pg.wait_for_timeout(3000)
    s.need(409 in d.codes, "the save was answered: changed elsewhere", d.codes)
    d.res["nobody is blamed, no copy yet"] = "Someone else" not in d.said() and "was restored" not in d.said() and d.copies() == []
    d.res["still unsaved"] = d.shell().get("saved") != "saved"
    if bobs:
        restore.fulfill(status=500, body='{"error":"disk full"}', headers=J)
    else:
        restore.abort()
    d.res["she is told"] = d.notice_has("Someone else changed", "(conflicted copy)", secs=60)
    print("  told:", d.said(), flush=True)
    s.shot(f"{d.case}-told")
    d.res["never called restored"] = "was restored" not in d.said()
    s.pg.wait_for_timeout(17000)
    d.res["one copy, with her words"] = len(d.copies()) == 1 and "ADATWO" in d.server(d.copies()[0])
    d.res["the file is the right one"] = ("BOBNEW" in d.server()) == bobs and "ADAONE" not in d.server() and "ADATWO" not in d.server()
    d.res["nothing left unsaved"] = bool(s.wait_for(d.saved, 20))


def undo(d):
    """undotyped, undofails."""
    s, done = d.s, d.case == "undotyped"
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.typed_and_saved("ADATWO")
        s.click_text("save-icon")
        d.pick_oldest("ADATWO")
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: d.page() == "live" and "ADATWO" not in d.dump() and "ADATWO" not in d.server(), 30, 0.2), "restored")
        s.need(s.wait_for(lambda: "history:undo" in (s.snapshot("targets") or {}), 10, 0.2), "Undo is offered")
        d.hold, d.holds_saves, d.codes = [], False, []
        s.click_text("history:undo")
        s.need(s.wait_for(lambda: d.hold, 20, 0.2), "the Undo was asked for, its answer waits")
        s.need(("ADATWO" in d.server()) == done, "undone on the server" if done else "not undone on the server")
        d.type("LATER")
        s.need(s.wait_for(lambda: (409 if done else 200) in d.codes, 20, 0.2), "the save was answered", d.codes)
        s.pg.wait_for_timeout(2000)
    d.res["no copy while the Undo is on its way"] = d.copies() == [] and "Someone else" not in d.said()
    d.res["unsaved as long as it is not"] = (d.shell().get("saved") != "saved") == done
    (_, route, answer), d.hold = d.hold[0], None
    if done:
        route.fulfill(response=answer)
        d.res["she is told"] = d.notice_has(f'{d.stem}.pptx" was restored', "(conflicted copy)", secs=60)
        d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "LATER" in d.server(d.copies()[0])
    else:
        route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
    print("  told:", d.said(), "/", (d.shell().get("history") or {}).get("note"), flush=True)
    s.shot(f"{d.case}-told")
    s.pg.wait_for_timeout(17000)
    t = d.server()
    d.res["the file is the right one"] = ("ADATWO" in t) == done and ("LATER" in t) != done
    d.res["page shows it, saved"] = d.page() == "live" and ("ADATWO" in d.dump()) == done and ("LATER" in d.dump()) != done and d.saved()
    d.res["no needless copy"] = len(d.copies()) == (1 if done else 0)
    print(f"  file={t!r} answers={d.codes}", flush=True)


def viewer(d):
    """An ordinary opening by someone who may only view: shown, read only, nothing sent or asked twice."""
    s = d.s
    s.pg.wait_for_timeout(12000)  # past the "slow to answer" and "read again" times
    d.res["the file is shown, read only"] = "TITLE" in d.dump() and d.shell().get("viewOnly") is True and d.page() == "live"
    d.edit()
    s.pg.keyboard.type("EDIT", delay=20)
    s.pg.wait_for_timeout(5000)
    s.shot("viewer")
    d.res["nothing saved, no message"] = d.puts == [] and d.server() == "TITLE" and not d.shell().get("notice")
    d.res["read once"] = d.gets == 1


def missing(d):
    """An ordinary opening of a file that is not there (any more)."""
    s = d.s
    with s.setup():
        r = s.ctx.request.delete(s.base + f"/api/files/{d.fid}")
        s.need(r.status < 300, "deleted", r.status)
        r = s.ctx.request.get(s.base + f"/api/files/{d.fid}")
        s.need(r.status == 404, "gone", r.status)
        d.gets = 0
        s.open("slides", path=f"/slides/?file={d.fid}&test")
    d.res["it is said"] = d.notice_has("Couldn't open the presentation", secs=20)
    print("  told:", d.said(), flush=True)
    s.shot("missing")
    s.pg.wait_for_timeout(12000)
    d.res["read only, asked once"] = d.shell().get("viewOnly") is True and d.gets == 1
    d.res["nothing saved"] = d.puts == []


def moving(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("BEFORE")
        d.edit()
    n, d.moving, told = 0, True, False
    while n < 40 and not d.shell().get("viewOnly"):
        s.pg.keyboard.type("x")
        told |= "Not saved: \u201cTeam\u201d is being moved" in d.said()
        s.pg.wait_for_timeout(350)
        n += 1
    assert d.shell().get("viewOnly"), "the page never noticed the move"
    s.pg.keyboard.type("LATE", delay=50)
    s.pg.keyboard.press("Escape")
    s.pg.wait_for_timeout(5000)
    print("  saves refused during the move:", d.refused, "said:", told, flush=True)
    d.res["typed words on the page"] = "LATE" in d.dump()
    d.res["not on the server, and not called saved"] = "LATE" not in d.server() and not d.saved()
    s.shot("moving")
    d.moving = False
    d.res["saved after the move"] = bool(s.wait_for(lambda: "LATE" in d.server() and d.saved(), 40))
    d.res["no copy"] = d.copies() == []
    d.res["the move is no conflict"] = d.refused == 0 or "changed" not in d.said()


def moved(d):
    """moved, movedsaved."""
    s, page, hook = d.s, d.s.pg, d.s.hookname
    file, copy, old, new = f"{d.stem}.pptx", f"{d.stem} (conflicted copy).pptx", f"ada/{d.stem}-old", f"ada/{d.stem}-new"
    place = lambda: d.get(f"/api/files/{d.fid}").headers.get("x-folder", "").strip('"')  # noqa: E731
    with s.setup():
        d.typed_and_saved("ADAONE")
        s.need(place() == old, "it is in the old folder", place())
        # Drive in a second tab: the file's Move, the new folder.
        s.pg = s.ctx.new_page()
        s.open("drive", path=f"/?test&dir={q(old)}")
        files = lambda: [f for f in s.snapshot("home.files") or [] if f["name"] == file and f.get("rect")]  # noqa: E731
        s.need(s.wait_for(files, 20), "the file is listed in Drive")
        r = files()[0]["rect"]
        s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        s.click_text("drive:head:sel:move")
        s.need(s.wait_for(lambda: "drive:move:search" in (s.snapshot("targets") or {}), 10), "the Move window is open")
        s.click_text("drive:move:search")
        s.pg.keyboard.type(f"{d.stem}-new", delay=20)
        row = f"drive:move:row:{d.stem}-new"
        s.need(s.wait_for(lambda: row in (s.snapshot("targets") or {}), 10), "the new folder is found")
        s.click_text(row)
        s.need(s.wait_for(lambda: ((s.snapshot("home.move_to") or {}).get("crumbs") or [""])[-1] == f"{d.stem}-new", 10), "the new folder is picked")
        s.click_text("drive:move:main")
        s.need(s.wait_for(lambda: place() == new, 20), "the file is in the new folder", place())
        s.shot(f"{d.case}-drive")
        s.pg.close()
        s.pg, s.hookname = page, hook
        page.bring_to_front()
        s.pg.wait_for_timeout(1000)
        if d.case == "movedsaved":
            d.typed_and_saved("ADAMID")
        d.put_by_other("ADAONE", "BOBNEW")
        s.need("BOBNEW" in d.server() and d.copies() == [], "bob's words are the file, and there is no copy yet")
    d.type("ADATWO")
    d.res["she is told"] = d.notice_has("Someone else changed", f'"{copy}"') and "in your own files" not in d.said()
    print("  told:", d.said(), flush=True)
    s.shot(f"{d.case}-told")
    rows = s.wait_for(d.copy_rows, 20) or []
    print("  copies:", [(f["name"], f["folder"]) for f in rows], flush=True)
    d.res["one copy, named as ever, in the new folder"] = [(f["name"], f["folder"]) for f in rows] == [(copy, new)]
    d.res["it holds her words"] = len(rows) == 1 and "ADATWO" in d.server(rows[0]["id"])
    d.res["the file keeps bob's"] = "BOBNEW" in d.server() and "ADATWO" not in d.server()
    d.type("AFTER")
    d.res["next edit goes on in the copy"] = bool(s.wait_for(lambda: "AFTER" in d.server(rows[0]["id"]), 40)) and len(d.copies()) == 1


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
                    s.sign_in("bob", PASSWORDS["bob"]) if case in ("own", "viewer") else s.sign_in("ada")
                    d = Deck(s, case)
                res = d.res
                {"cut": slow_way_back, "slow": slow_way_back, "refused": refused, "inflight": inflight, "undone": undone, "lostanswer": undone, "undotyped": undo, "undofails": undo, "viewer": viewer, "missing": missing, "moving": moving, "moved": moved, "movedsaved": moved, "waits": waits, "leaving": leaving, "cutsave": cutsave, "loginpage": loginpage, "fast": fast}.get(case, failed_save)(d)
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
