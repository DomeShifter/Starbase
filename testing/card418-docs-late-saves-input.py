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
      Download there gives no file (an empty one under the real name, before).
  password : the right password typed in the real question. WANTED: it opens, edits are saved, and typing the
      password is not answered with "This document isn't open yet".
  held : a save is on its way while she restores a version. WANTED: as restore.
  signedout : as restore, and signed out before the restored file is read. WANTED: she is told, the page stays
      (her words are not saved yet), and once signed in again it ends as restore does.
  guestback : as back, for someone who may edit the file but add nothing to its folder.
  refused : the server refuses a save (403) though she may still edit, then Send. WANTED: the bar comes back
      with the reason, and Send works once saves do.
  folder : the file's folder is moved while a save keeps failing. WANTED: saved in the same file, no copy.
  commenter : someone who may only comment, and the file changes before their comment is saved. WANTED: the file
      stays as it was changed, no copy, they are told, and the next comment is saved.
  older : Download > Word and .odt while an older version shows. WANTED: the downloaded words are the older
      version's, nothing is saved, and the document's next save downloads nothing by itself.
  marks : a document with a comment is opened, and again after a look at an older version. WANTED: the comment
      shows beside the page both times.
  early / earlycommenter : version history opened while the file is still being read, closed once it is there.
      WANTED: read-only while the history shows, then an edit (a commenter: a comment) is saved.
  title : a new name typed in the title box while the file arrives. WANTED: every letter is in the name, none
      in the document, and Enter renames the file.
  alone : (card 349) bob has only the file, not its folder; ada saves first, then he types. WANTED: ada's words are
      the file, his are a copy in HIS files, and the message says so.
  beside : (card 349) the same in ada's own folder. WANTED: the copy is beside the file, and nothing about own files.
  moved : (card 349) as beside, and the file was moved to another folder just before the other one saved. WANTED: the
      copy is in the NEW folder.
  restoremoved : (card 349) as restore, and the file was moved to another folder while the save kept failing. WANTED:
      the copy is in the NEW folder.
  inflight : (card 349) her save is answered "changed elsewhere" while her own Restore has no answer yet. WANTED: no
      copy and no word of someone else until the Restore is known; then one copy, from before the Restore.
  undone : (card 349) the same, but bob changed the file and the Restore fails. WANTED: never "was restored"; bob's
      words stay the file, hers are one copy, which is open.
  lostanswer : (card 349) as inflight, but the Restore is done on the server and its answer is cut off. WANTED: one
      copy with her words, the restored file stays, nothing is lost.
  undotyped / undofails : (card 349) Undo of a Restore while she types on, its answer held back; then done, or refused.
      WANTED: no copy before it is known. Done: the file is as before the Restore and her words are one copy.
      Refused: her words are saved in the file, no copy.
  firstsave : (card 349) the first save of an old .rtf (as a .doc) is refused with 403. WANTED: she is told another
      folder can be picked, and the folder she picks gets the .docx with her words; the .rtf is untouched.
  copyof : (card 349) "Make a copy" of an older version after the document was moved and its old folder deleted.
      WANTED: the copy is made, in her own files, and she is told its name.
  waits : (card 349) nobody touches the page while a save keeps failing, and after a Restore the copy does.
      WANTED: the save is tried again after 2, 4, 8, 16, 30 and 30 s, the copy every 15 s, never sooner.
  leaving : (card 349) closing the tab. WANTED: the browser asks first with a failed save and with a refused one
      (403), and does not ask once everything is saved.
  loginpage : (card 349) as beside, but something before the server answers the first copy with its own page (200, no
      file). WANTED: that is no copy: she is told it isn't saved, and the next try makes one copy with her words.
  loginsave : (card 349) an ordinary save is answered by such a page. WANTED: it is not called saved, it says why, and the
      words are saved in the file as soon as the server answers again.
  loginfirst : (card 349) the same with the first save of an old .rtf.
  logincopy : (card 349) such a page answers "Make a copy", of an older version and of the document. WANTED: no copy, and
      she is told so; then a real one is made.
  fast : typing on while each save takes 3 s: everything is saved and there is no conflicted copy.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, subprocess, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["back", "restore", "guest", "send", "cut", "text", "locked", "fast", "password", "held", "signedout", "guestback", "refused", "folder", "commenter", "older", "marks", "early", "earlycommenter", "title", "alone", "beside", "moved", "restoremoved", "inflight", "undone", "lostanswer", "undotyped", "undofails", "firstsave", "copyof", "waits", "leaving", "loginpage", "loginsave", "loginfirst", "logincopy"]
COMMENTERS = ("commenter", "earlycommenter")
GUESTS = ("guest", "guestback", "alone", *COMMENTERS)  # bob has the page, on ada's file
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


def with_words(b, text):
    """The .docx `b` with a first paragraph `text`."""
    src, out = zipfile.ZipFile(io.BytesIO(b)), io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            d = src.read(i.filename)
            if i.filename == "word/document.xml":
                assert d.count(b"<w:body>") == 1, "no body"
                d = d.replace(b"<w:body>", b"<w:body><w:p><w:r><w:t>" + text.encode() + b"</w:t></w:r></w:p>")
            z.writestr(i, d)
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
        self.refuse = self.out = False      # 403 to saves / 401 to reading the file and to making a copy
        self.save_delay = 0                 # seconds before a save goes on
        self.hold, self.held, self.puts = False, [], []
        self.restore, self.restores = None, []  # "done" / "fails" / "cut": a Restore's answer waits in `restores`
        self.refusals = []                  # the words in each save that was answered 403
        self.login_page = 0                 # so many copies are answered 200 with a page instead of a file
        self.login, self.logins = None, 0   # (method, address) that a sign-in page answers with 200, and how often it did
        self.times = {"save": [], "copy": []}  # when each save, and each refused try to make a copy, reached the network
        self.codes = []                     # what the server really answered to saves
        self.slow_read, self.reads = False, []  # the reading of the file waits in `reads`
        self.stem = f"c418-{case}-{secrets.token_hex(3)}"
        guest = case in GUESTS
        self.owner = api(s, "ada")
        self.other = self.owner if guest else api(s, "bob")
        folder = ""
        if case in ("folder", "alone", "beside", "moved", "restoremoved", "copyof", "firstsave"):
            for f in ("from", "to"):
                r = self.owner.post(s.base + f"/api/folders?name={self.stem}-{f}&path=ada")
                s.need(r.status in (200, 201), f"folder {f}", (r.status, r.text()[:200]))
            folder = f"ada/{self.stem}-from"
        if case in ("firstsave", "loginfirst"):
            self.seed = rb"{\rtf1\ansi\deff0{\fonttbl{\f0 Arial;}}\f0\fs24 \pard OLDLETTER\par}"
            r = self.owner.post(s.base + f"/api/files?folder={folder}&name={self.stem}.rtf&as_is=1", data=self.seed)
        else:
            r = self.owner.post(s.base + f"/api/new?kind=doc&name={self.stem}&folder={folder}&token={self.stem}")
        s.need(r.status < 300, "document made", (r.status, r.text()[:200]))
        self.fid = r.json()["id"]
        if case in COMMENTERS:
            a = self.owner.get(f"{s.base}/api/files/{self.fid}")
            r = self.owner.put(f"{s.base}/api/files/{self.fid}", data=with_words(a.body(), "OLDTEXT"), headers={"If-Match": a.headers["etag"]})
            s.need(r.status == 200, "words in it", (r.status, r.text()[:200]))
        self.share(self.fid, "comment" if case in COMMENTERS else "edit")
        self.open(self.fid)
        s.need(s.wait_for(lambda: self.page() == "live" and self.shell().get("title"), 40), "opened")

    def share(self, fid, role):
        r = self.owner.post(self.s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers=J)
        self.s.need(r.status < 400, "shared with bob", (r.status, r.text()[:200]))

    def open(self, fid):
        """The file in a new tab (a closed tab asks nothing)."""
        s = self.s
        if not s.pg.is_closed():
            s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        # No Save window (it needs a real click, and nothing can answer it): downloads go the way Firefox's do.
        s.pg.add_init_script("Object.defineProperty(window, 'showSaveFilePicker', {value: undefined})")
        self.downloads = []
        s.pg.on("download", lambda d: self.downloads.append(d))
        s.pg.on("response", lambda r: self.codes.append(r.status) if r.request.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url) else None)
        s.pg.route("**/api/**", self.meet)
        s.open("docs", path=f"/docs/?file={fid}&test")
        s.pg.wait_for_timeout(1500)

    def meet(self, route):
        r = route.request
        if self.cut:
            return route.abort()
        if self.login and r.method == self.login[0] and re.search(self.login[1], r.url.split("?")[0]):
            self.logins += 1
            return route.fulfill(status=200, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        copies = r.method == "POST" and "/api/files?" in r.url
        if self.out and (copies or (r.method == "GET" and re.search(r"/api/files/[0-9a-f]+$", r.url))):
            self.res["signed out was met"] = True
            return route.fulfill(status=401, body='{"error":"not signed in"}', headers=J)
        if self.slow_read and r.method == "GET" and r.url.split("?")[0].endswith(f"/api/files/{self.fid}"):
            self.reads.append(route)
            return None
        saves = r.method == "PUT" and re.search(r"/api/files/[0-9a-f]+$", r.url)
        if saves:
            self.puts.append((self.save_error, r.headers.get("if-match", "")))
            self.times["save"].append(time.monotonic())
            if self.hold:
                self.held.append(route)
                self.hold = False
                return None
            if self.save_delay:
                self.s.pg.wait_for_timeout(self.save_delay * 1000)
        if self.case == "firstsave" and r.method == "POST" and r.url.split("?")[0].endswith("/docx") and "folder=" not in r.url:
            self.puts.append((True, ""))
            return route.fulfill(status=403, body='{"error":"not allowed there"}', headers=J)
        if self.restore and r.method == "POST" and r.url.split("?")[0].endswith("/restore"):
            self.restores.append((route, None if self.restore == "fails" else route.fetch()))
            return None
        if self.refuse and saves:
            self.refusals.append(words(r.post_data_buffer))
            return route.fulfill(status=403, body='{"error":"not allowed just now"}', headers=J)
        if copies and self.login_page:
            self.login_page -= 1
            return route.fulfill(status=200, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        # restoremoved: the copy gets through at once, before the page reads the file (and its folder) again.
        if self.save_error and (saves or (copies and self.case != "restoremoved")):
            if copies:
                self.times["copy"].append(time.monotonic())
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
        return [f["id"] for f in self.copy_rows()]

    def copy_rows(self):
        return [f for f in self.get("/api/files").json()["files"] if self.stem in f["name"] and "conflicted" in f["name"]]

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

    def open_slowly(self):
        """The file in a new tab, its reading held until [`arrive`]."""
        self.slow_read = True
        self.open(self.fid)
        self.s.need(self.s.wait_for(lambda: self.reads, 20, 0.2), "the file is being read")
        self.s.need(self.page() == "returning" and self.shell().get("mode") == "viewing", "the page is held", (self.page(), self.shell().get("mode")))

    def arrive(self, text):
        self.slow_read = False
        for route in self.reads:
            route.continue_()
        self.reads = []
        assert self.s.wait_for(lambda: self.page() == "live" and text in self.text(), 30, 0.1), "the file never arrived"

    def pick_oldest(self, gone):
        s = self.s
        s.click_text("save-icon")
        rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
        assert s.wait_for(rows, 20, 0.2), "no older version in the panel"
        kept = self.get(f"/api/files/{self.fid}/versions").json()
        kept = kept["versions"] if isinstance(kept, dict) else kept
        oldest = f"history:row-{kept[-1]['v']}"
        s.click_text(oldest if oldest in rows() else rows()[-1])
        assert s.wait_for(lambda: self.page() == "older" and gone not in self.text(), 20, 0.2), "the older version never showed"

    def move_file(self):
        """To the other folder, by the owner, without the page."""
        s, at = self.s, f"ada/{self.stem}-to"
        r = self.owner.post(f"{s.base}/api/files/{self.fid}/move?folder={at}")
        s.need(r.status < 300, "file moved", (r.status, r.text()[:200]))
        place = self.get(f"/api/files/{self.fid}").headers.get("x-folder", "").strip('"')
        s.need(place == at, "it is in the new folder", place)
        return at

    def comments(self):
        z = zipfile.ZipFile(io.BytesIO(self.bytes()))
        return b"".join(z.read(n) for n in z.namelist() if "comments" in n)

    def notice_has(self, *parts, secs=40):
        return bool(self.s.wait_for(lambda: all(p in (self.shell().get("notice") or "") for p in parts), secs, 0.2))


def failed_save(d):
    """back, restore, held, signedout, guest, guestback, restoremoved."""
    s, how = d.s, "back" if d.case in ("back", "guestback") else "restore"
    with s.setup():
        d.typed_and_saved("ADAONE")
        if d.case == "held":
            d.hold = True
            d.typed("ADATWO")
            s.need(s.wait_for(lambda: d.held, 20, 0.2), "a save is on its way")
        else:
            d.save_error = True
            d.typed("ADATWO")
            s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a save failed")
            d.put_as_bob("ADAONE", "BOBNEW")
            s.need("BOBNEW" in d.server(), "bob's words are the file")
            if d.case == "restoremoved":
                at = d.move_file()
                s.need(d.copies() == [], "no copy yet")
    d.pick_oldest("ADATWO")
    d.out = d.case == "signedout"
    s.click_text("history:close" if how == "back" else "history:restore")
    s.pg.wait_for_timeout(2000)
    if d.out:
        d.res["told she is signed out"] = d.notice_has("You're signed out: sign in on the home screen")
        s.shot("signedout-said")
        d.res["the page stayed"] = "/docs/" in s.pg.url and d.page() == "returning"
        d.out = False
    if d.case != "restoremoved":  # there the copy is made already
        d.res["waiting work still counts as unsaved"] = d.shell().get("saved") != "saved"
    d.save_error = False
    if d.held:
        d.held[0].continue_()
    d.res["she is told"] = d.notice_has(f'{d.stem}.docx" was restored' if how == "restore" else "Someone else changed", "(conflicted copy)", *(["in your own files"] if d.case in GUESTS else []), secs=60)
    s.shot(f"{d.case}-told")
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "ADATWO" in d.server(d.copies()[0])
    if d.case == "restoremoved":
        d.res["the copy is in the new folder"] = [(f["name"], f["folder"]) for f in d.copy_rows()] == [(f"{d.stem} (conflicted copy).docx", at)]
        print("  copies:", [(f["name"], f["folder"]) for f in d.copy_rows()], flush=True)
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


def during_restore(d):
    """inflight, undone, lostanswer: a save is answered 409 while the Restore's own answer is held back."""
    s, done, bobs = d.s, d.case == "inflight", d.case == "undone"
    told = []
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.hold = True
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: d.held, 20, 0.2), "a save is on its way")
        if bobs:
            d.put_as_bob("ADAONE", "BOBNEW")
        d.pick_oldest("ADATWO")
        d.restore, d.codes = {"inflight": "done", "undone": "fails", "lostanswer": "cut"}[d.case], []
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: d.restores, 20, 0.2), "the Restore was asked for, its answer waits")
        t = d.server()
        s.need("ADAONE" not in t and ("BOBNEW" in t) == bobs, "the file on the server is as wanted", t)
        d.held[0].continue_()
        s.need(s.wait_for(lambda: 409 in d.codes, 20, 0.2), "the save was answered: changed elsewhere", d.codes)
    for _ in range(15):
        told.append(d.shell().get("notice") or "")
        s.pg.wait_for_timeout(200)
    d.res["no copy and nobody blamed while the Restore is on its way"] = d.copies() == [] and not any("Someone else" in t or "was restored" in t for t in told)
    d.res["still unsaved"] = d.shell().get("saved") != "saved"
    (route, answer), d.restore = d.restores[0], None
    if done:
        route.fulfill(response=answer)
    elif not bobs:
        route.abort()
        d.res["the lost answer is said"] = d.notice_has("Couldn't reach the server", secs=10)
    else:
        route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        d.res["the failed Restore is said"] = d.notice_has("Couldn't restore that version (disk full)", secs=10)
    d.res["she is told"] = d.notice_has(f'{d.stem}.docx" was restored' if done else "Someone else changed", "(conflicted copy)", secs=60)
    told.append(d.shell().get("notice") or "")
    print("  told:", told[-1], flush=True)
    s.shot(f"{d.case}-told")
    d.res["said as it was"] = any("was restored" in t for t in told) == done and any("Someone else" in t for t in told) != done
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "ADATWO" in d.server(d.copies()[0])
    s.pg.wait_for_timeout(5000)
    d.res["the file is the right one"] = "ADATWO" not in d.server() and "ADAONE" not in d.server() and ("BOBNEW" in d.server()) == bobs
    d.res["page shows the right one"] = d.page() == "live" and ("ADATWO" in d.text()) != done and d.saved()
    d.type(" AFTER")
    where = d.fid if done else d.copies()[0]
    d.res["next edit saved"] = bool(s.wait_for(lambda: "AFTER" in d.server(where), 40)) and len(d.copies()) == 1
    print(f"  puts={d.puts} answers={d.codes}", flush=True)


def undo(d):
    """undotyped, undofails."""
    s, done = d.s, d.case == "undotyped"
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.typed_and_saved("ADATWO")
        d.pick_oldest("ADATWO")
        s.click_text("history:restore")
        s.need(s.wait_for(lambda: d.page() == "live" and "ADATWO" not in d.text() and "ADATWO" not in d.server(), 30, 0.2), "restored")
        s.need(s.wait_for(lambda: "history:undo" in (s.snapshot("targets") or {}), 10, 0.2), "Undo is offered")
        d.restore, d.codes = "done" if done else "fails", []
        s.click_text("history:undo")
        s.need(s.wait_for(lambda: d.restores, 20, 0.2), "the Undo was asked for, its answer waits")
        s.need(("ADATWO" in d.server()) == done, "undone on the server" if done else "not undone on the server")
        d.typed("LATER")
        s.need(s.wait_for(lambda: (409 if done else 200) in d.codes, 20, 0.2), "the save was answered", d.codes)
        s.pg.wait_for_timeout(2000)
    d.res["no copy while the Undo is on its way"] = d.copies() == [] and "Someone else" not in (d.shell().get("notice") or "")
    d.res["unsaved as long as it is not"] = (d.shell().get("saved") != "saved") == done
    (route, answer), d.restore = d.restores[0], None
    if done:
        route.fulfill(response=answer)
        d.res["she is told"] = d.notice_has(f'{d.stem}.docx" was restored', "(conflicted copy)", secs=60)
        d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 20)) and "LATER" in d.server(d.copies()[0])
    else:
        route.fulfill(status=500, body='{"error":"disk full"}', headers=J)
        d.res["she is told"] = d.notice_has("Couldn't restore that version (disk full)", secs=10)
    print("  told:", d.shell().get("notice"), flush=True)
    s.shot(f"{d.case}-told")
    s.pg.wait_for_timeout(5000)
    t = d.server()
    d.res["the file is the right one"] = ("ADATWO" in t) == done and ("LATER" in t) != done
    d.res["page shows it, saved"] = d.page() == "live" and ("ADATWO" in d.text()) == done and ("LATER" in d.text()) != done and d.saved()
    d.res["no needless copy"] = len(d.copies()) == (1 if done else 0)
    d.typed_and_saved("AFTER")
    print(f"  file={t!r} puts={d.puts} answers={d.codes}", flush=True)


def firstsave(d):
    s, to = d.s, f"{d.stem}-to"
    made = lambda: [f for f in d.get("/api/files").json()["files"] if f["name"] == f"{d.stem}.docx"]  # noqa: E731
    with s.setup():
        s.need("OLDLETTER" in d.text(), "the letter is open")
        d.typed("ADAONE")
        s.need(s.wait_for(lambda: d.puts, 20, 0.2), "its first save was refused")
    # The save's own words say it (not the title row's message); they give way to "Saving" during each try.
    d.res["she is told what to do"] = bool(s.wait_for(lambda: "Another folder can be picked with the folder icon" in (d.shell().get("saved") or ""), 15, 0.2))
    print("  told:", d.shell().get("notice"), "/", d.shell().get("saved"), flush=True)
    s.shot("firstsave-told")
    s.pg.wait_for_timeout(3000)
    d.res["still unsaved, nothing made"] = d.shell().get("saved") != "saved" and "ADAONE" in d.text() and made() == []
    s.click_text("bar:place")
    place = lambda: s.snapshot("place") or {}  # noqa: E731
    assert s.wait_for(lambda: "docs:move:search" in (s.snapshot("targets") or {}), 15, 0.2), "the Move window never opened"
    # By its name: the list grows with every case, and a row outside the window can't be clicked.
    s.click_text("docs:move:search")
    s.pg.keyboard.type(to, delay=20)
    row = f"docs:move:row:{to}"
    assert s.wait_for(lambda: row in (s.snapshot("targets") or {}), 15, 0.2), "the folder is not in the list"
    s.pg.wait_for_timeout(800)
    s.click_text(row)
    # Move is off while a try is on its way, and one that starts while this script clicks gets no answer
    # until the click is over. So click just after a try was refused: the next is 4 seconds away or more.
    tries = len(d.puts)
    assert s.wait_for(lambda: len(d.puts) > tries, 40, 0.1), "the save was not tried again"
    s.pg.wait_for_timeout(500)
    s.click_text("docs:move:main")
    d.res["the pick is taken"] = bool(s.wait_for(lambda: place().get("picked") and place().get("folder") == f"ada/{to}", 10, 0.2))
    rows = s.wait_for(made, 60) or []
    print("  made:", [(f["name"], f["folder"]) for f in rows], flush=True)
    d.res["saved in the folder she picked"] = [f["folder"] for f in rows] == [f"ada/{to}"] and "ADAONE" in d.server(rows[0]["id"])
    d.res["then saved"] = bool(s.wait_for(d.saved, 20))
    d.res["the old file is untouched, no other copy"] = d.bytes() == d.seed and d.copies() == []


def copyof(d):
    s = d.s
    name = f"Copy of {d.stem}.docx"
    made = lambda: [f for f in d.get("/api/files").json()["files"] if f["name"] == name]  # noqa: E731
    with s.setup():
        d.typed_and_saved("ADAONE")
        s.need(made() == [], "no such copy yet")
        d.move_file()
        gone = f"ada/{d.stem}-from"
        r = d.owner.delete(f"{s.base}/api/folders?path={gone}")
        s.need(r.status < 300, "the old folder is deleted", (r.status, r.text()[:200]))
        r = d.owner.post(f"{s.base}/api/files?folder={gone}&name={d.stem}-probe.docx", data=d.bytes())
        s.need(r.status == 404, "nothing can be put there", (r.status, r.text()[:200]))
        d.pick_oldest("ADAONE")
    s.click_text("history:copy")
    # The copy opens in a new tab. Firefox draws nothing in the tab behind it, so reading the message there could wait for ever (27 Dec).
    s.wait_for(made, 15)
    s.pg.wait_for_timeout(1500)
    s.pg.bring_to_front()
    d.res["she is told its name"] = d.notice_has(f'Made "{name}"', secs=15)
    print("  told:", d.shell().get("notice"), flush=True)
    s.shot("copyof-told")
    rows = s.wait_for(made, 10) or []
    print("  made:", [(f["name"], f["folder"]) for f in rows], flush=True)
    d.res["one copy, in her own files"] = [f["folder"] for f in rows] == ["ada"]
    d.res["it is the older version"] = len(rows) == 1 and "ADAONE" not in d.server(rows[0]["id"])
    d.res["the document is untouched"] = "ADAONE" in d.server()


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
    d.res["she is told"] = d.notice_has("The document has changed since, so these changes are in", "(conflicted copy)")
    s.shot("send-told")
    t = d.server()
    d.res["the file keeps the newer words"] = "BOBNEW" in t and "TYPED" in t and "KEPT" not in t
    d.res["one copy, with the kept words"] = len(d.copies()) == 1 and "KEPT" in d.server(d.copies()[0])
    d.res["saved"] = bool(s.wait_for(d.saved, 20))
    d.open(d.fid)
    assert s.wait_for(lambda: d.page() == "live" and "TYPED" in d.text(), 30), "the file did not open again"
    s.pg.wait_for_timeout(5000)
    d.res["not offered again"] = not d.shell().get("unsent")


def refused(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("FIRST")
        d.cut = True
        d.typed("KEPT")
        s.need(s.wait_for(lambda: d.shell().get("saved") == "offline", 20), "offline")
        s.pg.close(run_before_unload=False)
        d.cut = False
        d.open(d.fid)
        s.need(s.wait_for(lambda: d.shell().get("unsent"), 30), "the bar")
        n, d.refuse = len(d.puts), True
        d.typed("TYPED")
        s.need(s.wait_for(lambda: len(d.puts) > n, 20, 0.2), "a save was refused")
        s.pg.wait_for_timeout(1500)
    s.click_text("save:unsent-send")
    d.res["she is told"] = d.notice_has("Not sent: your newest changes aren't saved yet", secs=15)
    s.shot("refused-told")
    d.res["the bar is back"] = bool(d.shell().get("unsent"))
    d.res["nothing lost meanwhile"] = "TYPED" in d.text() and not d.saved()
    d.refuse = False
    d.type(" MORE")
    d.res["the next save goes through"] = bool(s.wait_for(lambda: "TYPED MORE" in d.server() and d.saved(), 40))
    s.click_text("save:unsent-send")
    d.res["then Send makes one copy"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 30)) and "KEPT" in d.server(d.copies()[0])
    d.res["the file keeps the newer words"] = "TYPED MORE" in d.server() and "KEPT" not in d.server()


def folder(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error = True
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a save failed")
        r = d.owner.post(s.base + f"/api/folders/move?path=ada/{d.stem}-from&to=ada/{d.stem}-to")
        s.need(r.status == 200, "folder moved", (r.status, r.text()[:200]))
        at = lambda: d.owner.get(f"{s.base}/api/files/{d.fid}").headers.get("x-folder", "").strip('"')  # noqa: E731
        s.need(s.wait_for(lambda: at() == f"ada/{d.stem}-to/{d.stem}-from", 20), "the file is in the new place", at())
    d.save_error = False
    d.res["saved in the same file"] = bool(s.wait_for(lambda: "ADATWO" in d.server() and d.saved(), 60))
    d.typed("THREE")
    d.res["and the next edit"] = bool(s.wait_for(lambda: "THREE" in d.server() and d.saved(), 40))
    d.res["no needless copy"] = d.copies() == []


def first_come(d):
    """alone, beside, moved: the other one saved first, and this person's next save makes the copy."""
    s, alone = d.s, d.case == "alone"
    name, at = f"{d.stem} (conflicted copy).docx", f"ada/{d.stem}-from"
    with s.setup():
        d.typed_and_saved("PAGEONE")
        place = d.get(f"/api/files/{d.fid}").headers.get("x-folder", "").strip('"')
        s.need(place.startswith("~") and "/" not in place if alone else place == at, "the folder this person is told", place)
        s.need(d.copies() == [], "no copy yet")
        if d.case == "moved":
            at = f"ada/{d.stem}-to"
            r = d.owner.post(f"{s.base}/api/files/{d.fid}/move?folder={at}")
            s.need(r.status < 300, "file moved", (r.status, r.text()[:200]))
            place = d.get(f"/api/files/{d.fid}").headers.get("x-folder", "").strip('"')
            s.need(place == at, "it is in the new folder", place)
        d.put_as_bob("PAGEONE", "OTHERNEW")
        s.need("OTHERNEW" in d.server(), "the other one's words are the file")
    d.type(" PAGETWO")
    d.res["told whose version is where"] = d.notice_has("Someone else changed", f'"{name}"')
    said = d.shell().get("notice") or ""
    print("  told:", said, flush=True)
    d.res["own files named only when it is there"] = (f'"{name}" in your own files' in said) == alone
    s.shot(f"{d.case}-told")
    rows = s.wait_for(d.copy_rows, 20) or []
    d.res["one copy, named as ever, in the right folder"] = [(f["name"], f["folder"]) for f in rows] == [(name, "bob" if alone else at)]
    print("  copies:", [(f["name"], f["folder"]) for f in rows], flush=True)
    d.res["it holds this person's words"] = len(rows) == 1 and "PAGETWO" in d.server(rows[0]["id"])
    d.res["the file keeps the other's"] = "OTHERNEW" in d.server() and "PAGETWO" not in d.server()
    d.type(" AFTER")
    d.res["next edit goes on in the copy"] = bool(s.wait_for(lambda: "AFTER" in d.server(rows[0]["id"]), 40)) and len(d.copies()) == 1


def older(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("OLDWORD")
        # The next save makes this one a version of its own.
        d.put_as_bob("OLDWORD", "NEWWORD")
        d.open(d.fid)
        s.need(s.wait_for(lambda: d.page() == "live" and "NEWWORD" in d.text(), 30), "the newer file is open")
        s.click_text("save-icon")
        rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
        s.need(s.wait_for(rows, 20, 0.2), "older versions are listed")
    n, before = len(d.puts), d.bytes()
    # The version with words in it (the first one is a blank page, which would prove nothing).
    for row in rows():
        s.click_text(row)
        if s.wait_for(lambda: d.page() == "older" and "OLDWORD" in d.text(), 8, 0.2):
            break
    shown = d.text().split()
    assert shown == ["OLDWORD"], f"the older version never showed: {shown}"
    s.hook("stardocs.download")
    d.res["Word is downloaded"] = bool(s.wait_for(lambda: len(d.downloads) == 1, 20))
    got = open(d.downloads[0].path(), "rb").read() if d.downloads else b""
    d.res["it is the version shown"] = bool(got) and words(got).split() == shown and "NEWWORD" not in words(got)
    print(f"  shown={shown} downloaded={words(got) if got else None!r}", flush=True)
    s.hook("stardocs.downloadAs", ext="odt")
    d.res["and as .odt"] = bool(s.wait_for(lambda: len(d.downloads) == 2, 20))
    s.pg.wait_for_timeout(4000)
    d.res["the file is untouched"] = d.bytes() == before and len(d.puts) == n
    s.click_text("history:close")
    d.res["back to the newest"] = bool(s.wait_for(lambda: d.page() == "live" and "NEWWORD" in d.text(), 30))
    d.typed_and_saved("LATER")
    d.res["no download by itself"] = len(d.downloads) == 2 and "NEWWORD" in d.server()


def marks(d):
    s = d.s
    shows = lambda: bool(s.wait_for(lambda: d.page() == "live" and len(s.snapshot("balloons") or []) == 1, 20))  # noqa: E731
    with s.setup():
        d.typed_and_saved("ADAONE")
        s.hook("review.newComment", text="REMARK")
        s.need(s.wait_for(lambda: b"REMARK" in b"".join(zipfile.ZipFile(io.BytesIO(d.bytes())).read(n) for n in zipfile.ZipFile(io.BytesIO(d.bytes())).namelist() if "comments" in n) and d.saved(), 40), "the comment is saved")
    d.open(d.fid)
    d.res["the comment shows when opened"] = shows()
    s.click_text("save-icon")
    rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
    assert s.wait_for(rows, 20, 0.2), "no older version in the panel"
    s.click_text(rows()[0])
    assert s.wait_for(lambda: d.page() == "older", 20, 0.2), "the older version never showed"
    s.pg.wait_for_timeout(2000)
    s.click_text("history:close")
    d.res["and after version history"] = shows()
    s.shot("marks-after")


def early(d):
    """early, earlycommenter."""
    s, words_there = d.s, "OLDTEXT" if d.case in COMMENTERS else "ADAONE"
    with s.setup():
        if d.case == "early":
            d.typed_and_saved("ADAONE")
        d.open_slowly()
    s.hook("stardocs.versionHistory")
    shown = lambda: (d.shell().get("dialogs") or {}).get("versionHistory")  # noqa: E731
    assert s.wait_for(shown, 10, 0.2), "the history never opened"
    assert d.page() == "returning", "the file arrived too soon: nothing is proved"
    s.pg.wait_for_timeout(1000)
    d.arrive(words_there)
    s.pg.wait_for_timeout(1500)
    d.res["read-only while the history shows"] = bool(shown()) and d.shell().get("mode") == "viewing"
    s.shot(f"{d.case}-history")
    s.click_text("history:close")
    want = "commenting" if d.case in COMMENTERS else "editing"
    d.res[f"then {want}"] = bool(s.wait_for(lambda: not shown() and d.shell().get("mode") == want, 10, 0.2))
    if d.case in COMMENTERS:
        s.hook("review.newComment", text="CEARLY")
        d.res["a comment is saved"] = bool(s.wait_for(lambda: b"CEARLY" in d.comments() and d.saved(), 40))
    else:
        d.type(" LATER")
        d.res["an edit is saved"] = bool(s.wait_for(lambda: "LATER" in d.server() and d.saved(), 40))
    s.shot(f"{d.case}-after")
    d.res["no copy"] = d.copies() == []


def title(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.open_slowly()
        s.need(s.wait_for(lambda: "header:name" in (s.snapshot("targets") or {}), 20), "the title is there")
    n = len(d.puts)
    s.click_text("header:name")
    assert s.wait_for(lambda: d.shell().get("renaming") is not None, 10, 0.2), "the title box never opened"
    s.pg.keyboard.press("Control+a")
    name = f"{d.stem}-zebra"
    s.pg.keyboard.type(name[:6], delay=60)
    assert d.page() == "returning", "the file arrived too soon: nothing is proved"
    d.slow_read = False
    for route in d.reads:
        route.continue_()
    # The file arrives somewhere in the middle of these letters.
    s.pg.keyboard.type(name[6:-5], delay=150)
    assert s.wait_for(lambda: d.page() == "live" and "ADAONE" in d.text(), 30, 0.1), "the file never arrived"
    s.pg.keyboard.type(name[-5:], delay=150)
    s.pg.wait_for_timeout(500)
    print(f"  box={d.shell().get('renaming')!r} text={d.text()!r}", flush=True)
    d.res["every letter is in the name"] = d.shell().get("renaming") == name
    s.shot("title-typed")
    s.key("Enter")
    d.res["renamed"] = bool(s.wait_for(lambda: d.shell().get("title") == f"{name}.docx", 20))
    s.pg.wait_for_timeout(4000)
    d.res["nothing went into the document"] = d.text().split() == ["ADAONE"] and d.server().split() == ["ADAONE"] and len(d.puts) == n
    d.typed_and_saved("LATER")
    d.res["no copy"] = d.copies() == []


def commenter(d):
    s = d.s
    parts = lambda: b"".join(z.read(n) for z in [zipfile.ZipFile(io.BytesIO(d.bytes()))] for n in z.namelist() if "comments" in n)  # noqa: E731
    with s.setup():
        s.need(s.wait_for(lambda: "OLDTEXT" in d.text(), 20), "the words are on the page")
        d.save_error = True
        s.hook("review.newComment", text="CFIRST")
        s.need(s.wait_for(lambda: any(bad for bad, _ in d.puts), 30, 0.2), "a comment's save failed")
        s.need(s.wait_for(lambda: len(s.snapshot("balloons") or []) == 1, 10), "their comment shows")
        d.put_as_bob("OLDTEXT", "NEWTEXT")  # here: ada
    d.save_error = False
    d.res["told it was opened again"] = d.notice_has("while you were commenting, so it was opened again", secs=60)
    s.shot("commenter-told")
    d.res["the newer file is on the page"] = bool(s.wait_for(lambda: d.page() == "live" and "NEWTEXT" in d.text(), 30))
    d.res["the file is untouched, no copy"] = "NEWTEXT" in d.server() and b"CFIRST" not in parts() and d.copies() == []
    s.hook("review.newComment", text="CSECOND")
    d.res["the next comment is saved"] = bool(s.wait_for(lambda: b"CSECOND" in parts() and d.saved(), 40)) and "NEWTEXT" in d.server()


def password(d, fid, data):
    s = d.s
    early = []
    s.pg.keyboard.type("p", delay=50)
    for _ in range(8):
        early.append(d.shell().get("notice") or "")
        s.pg.wait_for_timeout(200)
    s.pg.keyboard.type("w", delay=50)
    s.shot("password-typed")
    d.res["not told the page isn't open"] = not any("isn't open yet" in n for n in [*early, d.shell().get("notice") or ""])
    s.key("Enter")
    d.res["it opens"] = bool(s.wait_for(lambda: d.page() == "live" and "WHOLE" in d.text(), 30))
    s.shot("password-opened")
    d.typed("AFTER")
    d.res["an edit is saved"] = bool(s.wait_for(lambda: d.bytes(fid) != data and d.saved(), 40))
    now = d.bytes(fid)
    print(f"  still locked: {now[:2] != b'PK'}", flush=True)
    d.res["with everything in it"] = now[:2] != b"PK" or ("WHOLE" in words(now) and "AFTER" in words(now))
    d.res["no copy"] = d.copies() == []


def unreadable(d):
    """cut, text, locked, password."""
    s, kind = d.s, d.case
    with s.setup():
        d.typed_and_saved("WHOLE")
        if kind in ("locked", "password"):  # the engine itself saves it with a password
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
    if kind == "password":
        s.pg.wait_for_timeout(3000)
        return password(d, fid, data)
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
    s.hook("stardocs.download")
    s.hook("stardocs.downloadAs", ext="odt")
    s.pg.wait_for_timeout(3000)
    d.res["no empty file is downloaded"] = d.downloads == []
    s.key("ctrl+s")
    s.pg.wait_for_timeout(3000)
    d.res["the file is untouched"] = d.bytes(fid) == data and len(d.puts) == n
    d.res["it still says why"] = d.notice_has("Couldn't open the document", why, secs=2)


def waited(times, wanted):
    """Each try came `wanted` seconds after the one before: never sooner, and at most 3 s late."""
    gaps = [round(b - a, 1) for a, b in zip(times, times[1:])]
    print(f"  between tries: {gaps}, wanted {wanted}", flush=True)
    return len(gaps) >= len(wanted) and all(w - 0.2 <= g <= w + 3 for g, w in zip(gaps, wanted))


def waits(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.save_error, d.times["save"] = True, []
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: d.times["save"], 20, 0.1), "a save failed")
    s.wait_for(lambda: len(d.times["save"]) >= 7, 110, 0.2)
    d.res["a failed save is tried again, each time later"] = waited(d.times["save"], [2, 4, 8, 16, 30, 30])
    d.res["still unsaved"] = d.shell().get("saved") != "saved" and "ADATWO" not in d.server()
    d.pick_oldest("ADATWO")
    s.click_text("history:restore")
    assert s.wait_for(lambda: d.times["copy"], 20, 0.1), "no copy was tried after the Restore"
    n = len(d.times["save"])
    s.wait_for(lambda: len(d.times["copy"]) >= 4, 60, 0.2)
    d.res["a failed copy is tried again every 15 s"] = waited(d.times["copy"], [15, 15, 15])
    d.res["the old work is never sent as a save again"] = len(d.times["save"]) == n
    d.save_error = False
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1 and d.saved(), 25)) and "ADATWO" in d.server(d.copies()[0])
    d.res["the restored file stays"] = "ADATWO" not in d.server() and "ADATWO" not in d.text()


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
        d.typed("ONE")
        s.need(s.wait_for(lambda: 500 in d.codes, 20, 0.1), "a save failed", d.codes)
        s.pg.wait_for_timeout(500)
    d.res["asks with a failed save"] = close() and not s.pg.is_closed()
    d.save_error, d.refuse = False, True
    with s.setup():
        d.typed("TWO")
        # The failed save of before may be tried, and refused, once more first.
        s.need(s.wait_for(lambda: any("TWO" in w for w in d.refusals), 20, 0.1), "her newest words were refused", d.refusals)
        s.pg.wait_for_timeout(5000)
        print(f"  refused: {d.refusals}", flush=True)
        s.need(sum("TWO" in w for w in d.refusals) == 1, "a refused save is not sent again by itself", d.refusals)
    d.res["asks with a refused save"] = close() and not s.pg.is_closed()
    s.shot("leaving")
    d.refuse = False
    d.typed("THREE")
    d.res["all of it saved"] = bool(s.wait_for(lambda: all(w in d.server() for w in ("ONE", "TWO", "THREE")) and d.saved(), 40))
    d.res["no copy"] = d.copies() == []
    d.res["does not ask when all is saved"] = not close() and s.pg.is_closed()


def loginpage(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.put_as_bob("ADAONE", "BOBNEW")
        d.login_page = 1
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: d.login_page == 0, 20, 0.1), "the copy was answered with a page")
        s.need(d.copies() == [], "nothing was made")
    s.pg.wait_for_timeout(1000)
    said = d.shell()
    print("  told:", said.get("notice"), "/", said.get("saved"), flush=True)
    d.res["not called a copy"] = "kept as" not in (said.get("notice") or "")
    d.res["said that it isn't saved"] = (said.get("saved") or "").startswith("failed: Not saved") and "a copy couldn't be made" in said["saved"]
    s.shot("loginpage")
    d.res["one copy, with her words"] = bool(s.wait_for(lambda: len(d.copies()) == 1, 30)) and "ADATWO" in d.server(d.copies()[0])
    d.res["then told and saved"] = d.notice_has("Someone else changed", "(conflicted copy)") and bool(s.wait_for(d.saved, 20))
    d.res["the file keeps bob's"] = "BOBNEW" in d.server() and "ADATWO" not in d.server()


FOREIGN = "something other than Starbase answered. Sign in on the home screen in another tab"


def loginsave(d):
    """loginsave, loginfirst."""
    s, first = d.s, d.case == "loginfirst"
    made = lambda: [f for f in d.get("/api/files").json()["files"] if d.stem in f["name"]]  # noqa: E731
    with s.setup():
        if first:
            s.need("OLDLETTER" in d.text(), "the letter is open")
        else:
            d.typed_and_saved("ADAONE")
        before = d.bytes()
        d.login = ("POST", r"/docx$") if first else ("PUT", r"/api/files/[0-9a-f]+$")
        d.typed("ADATWO")
        s.need(s.wait_for(lambda: d.logins, 20, 0.1), "the save was answered with a page")
    says = lambda: (d.shell().get("saved") or "").startswith(f"failed: Not saved: {FOREIGN}")  # noqa: E731
    d.res["said that it isn't saved, and why"] = bool(s.wait_for(says, 10, 0.1))
    print("  told:", d.shell().get("saved"), flush=True)
    s.shot(f"{d.case}-told")
    never = True
    for _ in range(25):
        never &= not d.saved()
        s.pg.wait_for_timeout(200)
    d.res["never called saved, tried again"] = never and d.logins >= 2
    d.res["nothing on the server"] = d.bytes() == before and len(made()) == 1
    d.res["one reason, not Offline as well"] = not d.shell().get("offlineBar")
    d.login = None
    d.res["then saved by itself"] = bool(s.wait_for(d.saved, 40))
    files = [f for f in made() if f["name"].endswith(".docx")]
    d.res["one file, with her words"] = len(files) == 1 and "ADATWO" in d.server(files[0]["id"]) and (not first or d.bytes() == d.seed)


def logincopy(d):
    s = d.s
    made = lambda: [f["name"] for f in d.get("/api/files").json()["files"] if d.stem in f["name"]]  # noqa: E731
    with s.setup():
        d.typed_and_saved("ADAONE")
        d.pick_oldest("ADAONE")
        d.login = ("GET", r"/versions/[^/]+$")
    s.click_text("history:copy")
    s.wait_for(lambda: d.logins, 15, 0.2)
    s.pg.wait_for_timeout(1500)
    s.pg.bring_to_front()  # a tab for the copy may be in front (see copyof)
    d.res["an older version: she is told"] = d.logins == 1 and d.notice_has(f"No copy made: {FOREIGN}", secs=10)
    d.res["and there is none"] = made() == [f"{d.stem}.docx"]
    s.shot("logincopy-older")
    d.login = None
    s.click_text("history:copy")
    d.res["then a real one"] = bool(s.wait_for(lambda: len(made()) == 2, 20))
    s.pg.wait_for_timeout(1500)
    s.pg.bring_to_front()
    s.need(d.notice_has('Made "Copy of', secs=15), "the other words are gone", d.shell().get("notice"))
    s.click_text("history:close")
    s.need(s.wait_for(lambda: d.page() == "live" and "ADAONE" in d.text(), 30, 0.2), "back in the document")
    d.login, d.logins = ("POST", r"/copy$"), 0
    s.hook("stardocs.makeCopy")
    s.wait_for(lambda: d.logins, 15, 0.2)
    s.pg.wait_for_timeout(1500)
    s.pg.bring_to_front()
    d.res["the document: she is told"] = d.logins == 1 and d.notice_has(f"No copy made: {FOREIGN}", secs=10)
    d.res["and there is no other"] = len(made()) == 2
    s.shot("logincopy-document")
    d.login = None
    s.hook("stardocs.makeCopy")
    d.res["then a real one too"] = bool(s.wait_for(lambda: len(made()) == 3, 20))
    print("  made:", made(), flush=True)


def fast(d):
    s = d.s
    with s.setup():
        d.typed_and_saved("START")
        s.hook("stardocs.downloadAs", ext="odt")
        s.need(s.wait_for(lambda: d.downloads, 20), "control: an open document does download")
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
                    s.sign_in(*(("bob", PASSWORDS["bob"]) if case in GUESTS else ("ada",)))
                    d = Doc(s, case)
                res = d.res
                {"send": send, "cut": unreadable, "text": unreadable, "locked": unreadable, "password": unreadable, "fast": fast, "refused": refused, "folder": folder, "commenter": commenter, "older": older, "marks": marks, "early": early, "earlycommenter": early, "title": title, "alone": first_come, "beside": first_come, "moved": first_come, "inflight": during_restore, "undone": during_restore, "lostanswer": during_restore, "undotyped": undo, "undofails": undo, "firstsave": firstsave, "copyof": copyof, "waits": waits, "leaving": leaving, "loginpage": loginpage, "loginsave": loginsave, "loginfirst": loginsave, "logincopy": logincopy}.get(case, failed_save)(d)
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
