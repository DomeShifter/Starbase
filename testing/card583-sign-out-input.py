#!/usr/bin/env python3
"""Card 583, real input: Slides asks about a half-written comment before it signs out, not after. Judged by the
requests the page sends and the browser's own question, so that it also runs against a build that doesn't ask.
 1  Sign out with half a comment: nothing is sent before the answer; Cancel keeps the words and the session
 2  Sign out and lose it: one request, and the browser doesn't ask again
 3  the server can't sign out (error, no answer): the page stays, says so, the words are there
 4  a change of the presentation that can't be saved: asked about before the request too, and the browser doesn't ask on top
 5  nothing half written: signed out at once, no question
 6  the comment's slide is gone and the words came back: leaving the page still asks
 7  a comment sent, its save still on the way: nothing is sent until it is saved, then signed out by itself
 8  Docs: the same question about a change that can't be saved; Cancel stays signed in
 9  the yes comes after the page gave up waiting: it says "Signing out", then goes to the sign-in page all the same
10  the same, and something was typed since: the browser asks, and who stays is told that they are signed out
11  Sheets: half a comment is asked about, and lost after a yes without the browser's question
12  Sheets: a note is saved by the click on the account button; no question, and it is in the file after signing in again
13  signed out, and the next page is slow to come: nobody chose to stay, so nothing is said about words on this page
14  the server can't sign out, that message is closed, and the yes comes late: closing it isn't typing, the browser doesn't ask
15  Sheets, a file that is not on the server yet: it is saved at once when the page is hidden, and when it is left
23  two documents, no answer for 15 s, and the yes comes after it: nothing is deleted
24  the open document has an earlier visit's copy: Stay sends it
27  a copy kept only under the username: Stay never sends it, alone or beside another document's; it is still offered
28  two earlier copies of the open document: Stay sends the newest and says that the other is still here
25  the same with new words that can't be sent yet: neither is lost, neither is written over
26  somebody else signs in while the question is open: their session isn't ended; from then on the server is asked who is signed
    in before any window, no answer opens none, and once they have left it asks again
29  the same question to the server from Docs and Slides
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only 1,5]. Needs starbase_ui.py (~/.claude/tools)."""
import io, json, os, sys, time, zipfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c583-out", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http")).rstrip("/")
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
only = args[args.index("--only") + 1].split(",") if "--only" in args else None
COMMENT = "tool:Add comment (Ctrl+Alt+M)"
fails, ran = [], 0


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        fails.append(name)


class Page:
    """A new file in ada's page, and what happens there in its order."""

    def __init__(self, s, app="slides"):
        self.s, self.seen, self.stay = s, [], False
        s.base = base  # plain http, as people have it
        s.sign_in("ada")
        s.pg.on("dialog", self.dialog)
        s.pg.on("request", lambda r: self.seen.append("logout") if r.url.endswith("/api/logout") else None)
        s.open(app); time.sleep(3)
        s.need(s.pg.evaluate("window.isSecureContext") is False, "plain http")

    def dialog(self, d):
        self.seen.append("browser asks")
        d.dismiss() if self.stay else d.accept()

    def state(self):
        """What the page says of itself; nothing once it has left for the sign-in page."""
        try:
            return self.s.snapshot() or {}
        except Exception:
            return {}

    def shell(self): return self.state().get("shell") or {}
    def says(self):
        """The message bar's words; Drive has it under a name of its own."""
        state = self.state()
        bar = state.get("bar") or state.get("message_bar") or {}
        return str(bar.get("text") if isinstance(bar, dict) else bar)

    def targets(self): return self.state().get("targets") or {}
    def comment(self): return self.shell().get("comment") or {}

    def signed_in(self): return self.s.ctx.request.get(base + "/api/users").status == 200

    def watch(self, seconds):
        """Waits, and lets the requests and questions of that time arrive in `seen` (a plain sleep doesn't)."""
        self.s.pg.wait_for_timeout(seconds * 1000)

    def half(self, words="half a thought"):
        self.s.click_text(COMMENT); time.sleep(1)
        self.s.pg.keyboard.type(words, delay=25); time.sleep(0.5)
        self.s.key("Escape"); time.sleep(0.5)
        self.s.need(self.comment().get("kept") == 1, "half a comment is kept", self.comment())
        self.s.need(self.s.wait_for(lambda: not self.s.snapshot("dirty"), 30), "the presentation is saved")
        time.sleep(1)
        self.seen.clear()

    def sign_out(self):
        self.s.click_text("account:avatar")
        row = lambda: self.targets().get("account:row:signout")
        self.s.need(self.s.wait_for(row, 10), "the account menu is open")
        for _ in range(20):  # it opens with a movement: a click counts once the row stands still
            at = row(); time.sleep(0.5)
            if at and at == row():
                break
        self.s.click_text("account:row:signout"); self.watch(2.5)

    def words_back(self):
        if COMMENT not in self.targets():
            return "the page is gone"
        self.s.click_text(COMMENT); time.sleep(1)
        return self.comment().get("text")


def one(p, s):
    p.stay = True
    p.half()
    p.sign_out()
    s.shot(f"{br}-1-asked")
    check("1 nothing is sent before the answer", p.seen == [], p.seen)
    check("1 the question is there", "signout:Cancel" in p.targets(), sorted(p.targets())[:60])
    if "signout:Cancel" in p.targets():
        s.click_text("signout:Cancel"); time.sleep(1)
    check("1 Cancel: still signed in, nothing sent", p.signed_in() and p.seen == [], p.seen)
    check("1 the words are still there", p.words_back() == "half a thought", p.comment())


def answer_yes(p, s):
    p.sign_out()
    if "signout:Sign out" in p.targets():
        s.click_text("signout:Sign out"); p.watch(4)


def two(p, s):
    p.half()
    answer_yes(p, s)
    check("2 one request, and the browser doesn't ask on top", p.seen == ["logout"], p.seen)
    check("2 signed out", not p.signed_in())
    s.shot(f"{br}-2-signed-out")


def three(p, s):
    p.stay = True
    p.half()
    answers = {"error": lambda r: r.fulfill(status=500, body="no"), "no answer": lambda r: r.abort(), "silence": lambda r: None}
    for how, answer in answers.items():
        if "message-bar:close" in p.targets():  # the last one's message
            s.click_text("message-bar:close"); time.sleep(1)
        s.need("could not sign out" not in p.says().lower(), "no message yet")
        s.ctx.route("**/api/logout", answer)
        p.seen.clear()
        answer_yes(p, s)
        if how == "silence":
            check("3 silence: it says nothing yet", "could not sign out" not in p.says().lower(), p.says())
            p.watch(14)
        check(f"3 {how}: it was tried once, the page stays", p.seen == ["logout"] and p.comment().get("kept") == 1, (p.seen, p.comment()))
        check(f"3 {how}: it says so", "could not sign out" in p.says().lower(), p.says())
        s.shot(f"{br}-3-{how.replace(' ', '-')}")
        if how != "silence":  # letting go of a held request sends it, and a late yes signs out (case 9)
            s.ctx.unroute("**/api/logout")
    check("3 the words are still there", p.words_back() == "half a thought", p.comment())


def no_saves(s):
    s.ctx.route("**/api/files/**", lambda r: r.fulfill(status=500, body="no") if r.request.method in ("PUT", "POST") else r.continue_())


def unsaved(n, p, s):
    """Sign out with a change that can't be saved: the question comes before the request."""
    p.seen.clear()
    p.sign_out()
    s.shot(f"{br}-{n}-asked")
    check(f"{n} nothing is sent before the answer", p.seen == [] and "signout:Cancel" in p.targets(), (p.seen, sorted(p.targets())[:60]))
    if "signout:Cancel" in p.targets():
        s.click_text("signout:Cancel"); time.sleep(1)
    check(f"{n} Cancel: still signed in, nothing sent", p.signed_in() and p.seen == [], p.seen)
    answer_yes(p, s)
    check(f"{n} yes: one request, and the browser doesn't ask on top", p.seen == ["logout"] and not p.signed_in(), p.seen)


def four(p, s):
    p.stay = True
    p.half()
    no_saves(s)
    s.hook("slide.new"); time.sleep(3)
    unsaved(4, p, s)


def five(p, s):
    s.hook("slide.new"); time.sleep(1)
    s.need(s.wait_for(lambda: not s.snapshot("dirty"), 30), "saved")
    p.seen.clear()
    p.sign_out(); p.watch(2)
    check("5 signed out at once, no question", p.seen == ["logout"] and not p.signed_in(), p.seen)


def six(p, s):
    p.stay = True
    s.hook("slide.new"); time.sleep(1)
    p.half()
    s.hook("slide.delete"); time.sleep(1)
    s.need(p.words_back() == "half a thought", "the words came back", p.comment())
    s.shot(f"{br}-6-slide-gone")
    s.need(s.wait_for(lambda: not s.snapshot("dirty"), 30), "saved")
    time.sleep(1); p.seen.clear()
    try:
        s.pg.reload(timeout=4000)
    except Exception as e:  # the reload that was refused
        print("reload:", type(e).__name__, flush=True)
    time.sleep(1)
    check("6 the browser asks", p.seen == ["browser asks"], p.seen)


def seven(p, s):
    held = []
    s.ctx.route("**/api/files/**", lambda r: held.append(r) if r.request.method in ("PUT", "POST") else r.continue_())
    s.click_text(COMMENT); time.sleep(1)
    s.pg.keyboard.type("a whole thought", delay=25)
    s.pg.keyboard.press("Control+Enter"); p.watch(4)
    s.need(held, "the save is on its way")
    p.seen.clear()
    p.sign_out()
    s.shot(f"{br}-7-asked")
    check("7 nothing is sent while the save is on its way", p.seen == [] and "signout:Cancel" in p.targets(), p.seen)
    for r in held:
        r.continue_()
    p.watch(8)
    check("7 saved: signed out by itself, no question of the browser", p.seen == ["logout"] and not p.signed_in(), p.seen)


def eight(p, s):
    p.stay = True
    no_saves(s)
    for _ in range(40):
        if s.snapshot("caret") and s.snapshot("pages"):
            break
        time.sleep(0.5)
    x, y = s.snapshot("pages")[0][:2]
    s.click_xy(x + 120, y + 150); time.sleep(1)
    s.pg.keyboard.type("A few words", delay=60); p.watch(4)
    s.need("A few words" in str(s.snapshot("text")), "the words are in the document", s.snapshot("text"))
    unsaved(8, p, s)


def late(n, p, s, typed):
    p.stay = typed
    p.half()
    held = []
    s.ctx.route("**/api/logout", lambda r: held.append(r))
    s.pg.evaluate("localStorage.setItem('starbase.settings', localStorage.getItem('starbase.settings') || '{}')")
    answer_yes(p, s)
    check(f"{n} it says that signing out is under way", "signing out" in p.says().lower(), p.says())
    p.watch(14)
    check(f"{n} no answer: it says so", len(held) == 1 and "could not sign out" in p.says().lower(), (len(held), p.says()))
    if typed:
        s.click_text(COMMENT); time.sleep(1)
        s.pg.keyboard.type(" and more", delay=25); time.sleep(0.5)
    p.seen.clear()
    held[0].continue_(); p.watch(6)
    check(f"{n} signed out, this browser's copy of the settings is gone", not p.signed_in()
          and s.pg.evaluate("localStorage.getItem('starbase.settings')") is None)
    if not typed:
        check(f"{n} the page has gone, without a question", p.seen == [] and COMMENT not in p.targets() and "/slides" not in s.pg.url, (p.seen, s.pg.url))
        return
    check(f"{n} the browser asks", p.seen == ["browser asks"], p.seen)
    check(f"{n} it says what is the case", "you are signed out" in p.says().lower(), p.says())
    check(f"{n} the words are there", "and more" in str(p.comment()), p.comment())


def nine(p, s): late(9, p, s, False)
def ten(p, s): late(10, p, s, True)


def eleven(p, s):
    s.hook("selection.set", range="D3"); time.sleep(0.5)
    s.key("ctrl+alt+m"); time.sleep(1)
    s.pg.keyboard.type("half a comment", delay=25); time.sleep(0.5)
    s.need("Comment" in p.targets(), "the comment can be sent", sorted(p.targets())[:60])
    p.seen.clear()
    p.sign_out()
    s.shot(f"{br}-11-asked")
    check("11 nothing is sent before the answer", p.seen == [] and "signout:Cancel" in p.targets(), (p.seen, sorted(p.targets())[:60]))
    if "signout:Cancel" in p.targets():
        s.click_text("signout:Cancel"); time.sleep(1)
    check("11 Cancel: still signed in, the comment's box is there", p.signed_in() and p.seen == [] and "Comment" in p.targets(), p.seen)
    answer_yes(p, s)
    check("11 yes: one request, and the browser doesn't ask on top", p.seen == ["logout"] and not p.signed_in(), p.seen)


def twelve(p, s):
    file = s.snapshot("fileId")
    s.need(file, "the file has an id")
    s.hook("selection.set", range="D3"); time.sleep(0.5)
    s.key("shift+F2"); time.sleep(1)
    s.pg.keyboard.type("a whole note", delay=25)
    p.seen.clear()
    p.sign_out(); p.watch(8)
    check("12 signed out, no question", p.seen == ["logout"] and not p.signed_in(), p.seen)
    s.sign_in("ada")
    s.open("sheets", path=f"/?file={file}&test")
    s.need(s.wait_for(lambda: s.snapshot("sheets"), 60), "the file is open again")
    time.sleep(3); s.hook("selection.set", range="D3"); time.sleep(1)
    check("12 the note is in the file", (s.snapshot("cell") or {}).get("note") == "a whole note", s.snapshot("cell"))


def thirteen(p, s):
    p.half()
    held, said = [], []
    s.ctx.route(lambda url: True, lambda r: held.append(time.time()) if r.request.resource_type == "document" else r.fallback())
    # The page tells its message itself: it can't be asked while the next one is on its way.
    s.pg.on("console", lambda m: said.append((time.time(), m.text)) if m.text.startswith("BAR ") else None)
    s.pg.evaluate(f"""() => {{ const h = window.{s.hookname}; setInterval(async () =>
        console.log('BAR ' + JSON.stringify(JSON.parse(await h.wait(h.state())).ok.bar || null)), 300); }}""")
    p.watch(2)
    s.need(said, "the page tells its message")
    answer_yes(p, s); p.watch(4)
    s.need(held and p.seen[:1] == ["logout"], "signed out, the next page is on its way", (len(held), p.seen))
    late = [text for at, text in said if at > held[0] + 3.5]
    s.need(late, "the page still told its message after the 3 s", len(said))
    check("13 nothing is said about words on this page", not any("you are signed out" in t.lower() for t in late), late[-1])
    check("13 one request, no question", p.seen == ["logout"], p.seen)


def fourteen(p, s):
    p.stay = True
    no_saves(s)
    s.hook("slide.new"); time.sleep(3)
    held = []
    s.ctx.route("**/api/logout", lambda r: held.append(r))
    answer_yes(p, s); p.watch(14)
    s.need(len(held) == 1 and "could not sign out" in p.says().lower(), "no answer: it says so", (len(held), p.says()))
    s.click_text("message-bar:close"); p.watch(2)
    s.need("could not sign out" not in p.says().lower(), "the message is closed", p.says())
    p.seen.clear()
    held[0].continue_(); p.watch(6)
    check("14 the page has gone, without a question", p.seen == [] and not p.signed_in() and "/slides" not in s.pg.url, (p.seen, s.pg.url))


def fifteen(p, s):
    p.stay = True
    saves = []
    s.pg.on("request", lambda r: saves.append(r.url) if "/api/files" in r.url and r.method in ("PUT", "POST") else None)
    hidden = """on => { Object.defineProperty(document, 'hidden', {configurable: true, get: () => on});
        Object.defineProperty(document, 'visibilityState', {configurable: true, get: () => on ? 'hidden' : 'visible'});
        document.dispatchEvent(new Event('visibilitychange')); }"""
    for how in ("hidden", "left"):
        s.hook("file.new"); time.sleep(1)
        s.hook("selection.set", range="B2"); time.sleep(0.5)
        s.pg.keyboard.type(f"word {how}", delay=20); s.pg.keyboard.press("Enter")
        p.watch(0.4); saves.clear(); p.seen.clear()
        if how == "hidden":
            s.pg.evaluate(hidden, True); s.pg.evaluate(hidden, False)
        else:
            s.pg.evaluate("setTimeout(() => location.reload(), 0)")
        p.watch(0.8)  # by itself it goes 1.5 s after the last change
        if how == "left":
            check("15 left: the browser asks", p.seen == ["browser asks"], p.seen)
        check(f"15 {how}: saved at once", len(saves) >= 1, saves)
        p.watch(4)


W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
RELS = "http://schemas.openxmlformats.org/package/2006/relationships"
TYPES = "http://schemas.openxmlformats.org/package/2006/content-types"
OFFICE = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
MAIN = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"


def word_file():
    parts = {
        "[Content_Types].xml": f'<Types xmlns="{TYPES}"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Override PartName="/word/document.xml" ContentType="{MAIN}"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="{RELS}"><Relationship Id="rId1" Type="{OFFICE}" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'<w:document xmlns:w="{W}"><w:body><w:p><w:r><w:t>start</w:t></w:r></w:p></w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as z:
        for name, xml in parts.items():
            z.writestr(name, '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>' + xml)
    return out.getvalue()


class Docs(Page):
    """Ada's documents, each in a tab of the same browser."""

    def __init__(self, s):
        self.s, self.seen, self.stay, self.made = s, [], False, {}
        s.base = base
        s.sign_in("ada")
        s.ctx.on("request", lambda r: self.seen.append("logout") if r.url.endswith("/api/logout") else None)

    def make(self, name):
        r = self.s.ctx.request.post(f"{base}/api/files?folder=&name={name}-{int(time.time() * 1000)}.docx", data=word_file())
        self.s.need(r.status in (200, 201), "document made", r.status)
        self.made[name] = r.json()["id"]
        return self.made[name]

    def tab(self, path, app="docs"):
        self.s.pg = pg = self.s.ctx.new_page()
        pg.bring_to_front()
        pg.on("dialog", self.dialog)
        self.s.open(app, path=path)
        if app == "docs":
            self.s.need(self.s.wait_for(lambda: self.shell().get("page") == "live" and self.shell().get("title"), 60), "opened")
        pg.wait_for_timeout(2500)
        return pg

    def doc(self, name): return self.tab(f"/docs/?file={self.made[name]}&test")

    def on(self, pg):
        self.s.pg = pg
        pg.bring_to_front(); pg.wait_for_timeout(500)

    def type(self, words):
        r = (self.s.snapshot("pageRects") or [[200, 150, 800, 400]])[0]
        self.s.click_xy(r[0] + r[2] / 2, r[1] + 105)
        self.s.pg.keyboard.type(words + " ", delay=25)

    def offline(self, words, pg=None):
        """This tab's documents can't be sent: typed, and kept in the browser."""
        no_files(self.s.pg)
        self.type(words)
        self.s.need(self.s.wait_for(lambda: self.shell().get("saved") == "offline", 60), "offline")
        self.s.pg.wait_for_timeout(1500)
        self.seen.clear()

    def copies(self):
        """Files with a copy in the browser; asked from any page of the site."""
        keys = self.s.pg.evaluate("Object.keys(localStorage).filter(k => k.startsWith('starbase.unsent.'))")
        return sorted(n for n, i in self.made.items() if any(i in k for k in keys))

    def window(self):
        """The question's words (the page says them as the name of a target)."""
        return next((t[len("signout:says:"):] for t in self.targets() if t.startswith("signout:says:")), "")

    def press(self, which, seconds=4):
        if f"signout:{which}" not in self.targets():
            return print(f"  no button {which}", flush=True)
        self.s.click_text(f"signout:{which}"); self.watch(seconds)


def no_files(pg):
    pg.route("**/api/files/**", lambda r: r.abort() if r.request.method in ("PUT", "POST") else r.fallback())


def sixteen(p, s):
    p.make("Letter")
    p.doc("Letter")
    p.sign_out(); p.watch(3)
    check("16 all sent: signed out at once", p.seen == ["logout"] and not p.signed_in(), p.seen)
    s.sign_in("ada")
    pg = p.doc("Letter")
    p.offline("not sent")
    s.need(p.copies() == ["Letter"], "kept in this browser", p.copies())
    p.sign_out()
    s.shot(f"{br}-16-one-document")
    check("16 it names the document, nothing is sent", '"Letter' in p.window() and p.seen == [], (p.window(), p.seen))
    p.press("Cancel")
    check("16 Stay: signed in, still kept", p.signed_in() and p.seen == [] and p.copies() == ["Letter"], (p.seen, p.copies()))
    answers = {"no answer": lambda r: r.abort(), "an error": lambda r: r.fulfill(status=502, body="no"),
               "the Wi-Fi's own page": lambda r: r.fulfill(status=200, content_type="text/html", body="<h1>Welcome to our Wi-Fi</h1>")}
    for how, answer in answers.items():
        pg.route("**/api/logout", answer)
        p.seen.clear()
        p.sign_out(); p.press("Sign out")
        check(f"16 {how}: nothing is deleted, the page stays", p.seen == ["logout"] and p.copies() == ["Letter"] and "/docs" in pg.url, (p.seen, p.copies(), pg.url))
        check(f"16 {how}: it says so", "could not sign out" in p.says().lower() and "still in this browser" in p.says(), p.says())
        pg.unroute("**/api/logout")
    s.shot(f"{br}-16-no-answer")
    p.stay = True
    p.seen.clear()
    p.sign_out(); p.press("Sign out", 6)
    check("16 yes: one request, no question of the browser", p.seen == ["logout"] and not p.signed_in(), p.seen)
    check("16 yes: deleted here", p.copies() == [] and "/docs" not in pg.url, (p.copies(), pg.url))


def two_kept(p, s):
    p.make("Letter"); p.make("Budget-notes")
    p.doc("Budget-notes")
    p.offline("about money")
    second = s.pg
    first = p.doc("Letter")
    p.offline("dear you")
    s.need(p.copies() == ["Budget-notes", "Letter"], "both are kept", p.copies())
    return first, second


def seventeen(p, s):
    first, second = two_kept(p, s)
    second.close()
    p.on(first)
    p.sign_out()
    s.shot(f"{br}-17-two-documents")
    check("17 both are named", '"Letter' in p.window() and '"Budget-notes' in p.window(), p.window())
    p.press("Cancel")
    check("17 Stay: it says which one to open", 'open "budget-notes' in p.says().lower(), p.says())
    s.shot(f"{br}-17-stay")
    p.doc("Budget-notes")
    check("17 that one can be sent", "save:unsent-send" in p.targets(), sorted(p.targets())[:60])
    p.on(first)
    p.sign_out(); p.press("Sign out", 6)
    check("17 yes: both deleted", p.copies() == [] and not p.signed_in(), p.copies())


def eighteen(p, s):
    p.make("Letter")
    p.doc("Letter")
    p.offline("not sent")
    s.pg.close(run_before_unload=False)
    p.tab("/?test", app="drive")
    p.seen.clear()
    p.sign_out()
    s.shot(f"{br}-18-drive")
    check("18 Drive asks and names it", '"Letter' in p.window() and p.seen == [], (p.window(), p.seen))
    s.pg.set_viewport_size({"width": 360, "height": 700}); p.watch(1.5)
    s.shot(f"{br}-18-phone")
    at = [p.targets().get(f"signout:{b}") for b in ("Cancel", "Sign out")]
    check("18 both buttons are on a narrow screen", all(a and 0 < a[0] < 360 for a in at), at)
    p.press("Sign out", 6)
    check("18 yes: deleted, signed out", p.copies() == [] and p.seen == ["logout"] and not p.signed_in(), (p.copies(), p.seen))


def nineteen(p, s):
    p.make("Letter")
    pg, held = p.doc("Letter"), []
    p.offline("not sent")
    pg.route("**/api/logout", lambda r: held.append(r))
    p.stay = True
    p.sign_out(); p.press("Sign out", 17)
    s.need(len(held) == 1 and "could not sign out" in p.says().lower(), "no answer: it says so", (len(held), p.says()))
    p.sign_out(); p.press("Cancel", 1)
    held[0].continue_(); p.watch(6)
    check("19 the late yes deletes nothing and the page stays", p.copies() == ["Letter"] and "/docs" in pg.url and not p.signed_in(), (p.copies(), pg.url))
    check("19 it says what is the case", "you are signed out. your unsent changes are still in this browser" in p.says().lower(), p.says())
    s.shot(f"{br}-19-late-yes")


def twenty(p, s):
    p.make("Letter")
    second = p.doc("Letter")
    first = p.doc("Letter")
    p.offline("from the first")
    p.sign_out(); p.press("Sign out", 6)
    s.need(not p.signed_in(), "signed out")
    check("20 deleted", p.copies() == [], p.copies())
    p.on(second)
    second.route("**/api/**", lambda r: r.abort())
    p.type("from the second")
    s.need(s.wait_for(lambda: p.shell().get("saved") == "offline", 60), "the second tab is offline")
    p.watch(4)
    check("20 nothing is written again", p.copies() == [], p.copies())
    check("20 its bar says so", "only in this tab" in (p.shell().get("offlineBar") or ""), p.shell().get("offlineBar"))
    s.shot(f"{br}-20-second-tab")


def twenty_one(p, s):
    p.make("Letter")
    p.doc("Letter")
    p.offline("not sent")
    s.pg.close(run_before_unload=False)
    pg, held = p.tab("/?test", app="drive"), []  # nothing of its own to lose: only the deletion can make it ask
    pg.route("**/api/logout", lambda r: held.append(r))
    p.stay = True
    p.sign_out(); p.press("Sign out", 2)
    s.need(len(held) == 1, "the request is on its way", len(held))
    p.seen.clear()
    pg.evaluate("setTimeout(() => location.reload(), 0)"); p.watch(3)
    check("21 the browser asks", p.seen == ["browser asks"], p.seen)
    check("21 the copy is there", p.copies() == ["Letter"], p.copies())
    held[0].continue_(); p.watch(6)
    check("21 who stayed is signed out after the yes, and it is deleted", p.copies() == [] and not p.signed_in(), p.copies())


def twenty_two(p, s):
    p.make("Letter")
    pg = p.doc("Letter")
    p.offline("ada's words")
    s.ctx.request.post(base + "/api/login", data=json.dumps({"username": "bob", "password": "bobspassword"}), headers={"content-type": "application/json"})
    pg.unroute("**/api/files/**")
    p.watch(15)  # the page hears it with its next answer
    who = s.ctx.request.get(base + "/api/info").json()
    s.need("bob" in json.dumps(who), "bob is signed in", who)
    p.seen.clear()
    p.sign_out()
    s.shot(f"{br}-22-somebody-else")
    check("22 no question, no request", p.seen == [] and "signout:Sign out" not in p.targets(), (p.seen, p.window()))
    check("22 it says whose page it is", "this page belongs to ada" in p.says().lower(), p.says())
    p.press("Sign out")
    check("22 bob is still signed in, ada's copy is there", p.signed_in() and p.copies() == ["Letter"], p.copies())


def words_of(s, i):
    """What a document on the server says."""
    r = s.ctx.request.get(f"{base}/api/files/{i}")
    return zipfile.ZipFile(io.BytesIO(r.body())).read("word/document.xml").decode() if r.status == 200 else f"status {r.status}"


def twenty_three(p, s):
    first, second = two_kept(p, s)
    second.close()
    p.on(first)
    held = []
    first.route("**/api/logout", lambda r: held.append(r))
    p.stay = True
    p.sign_out(); p.press("Sign out", 17)
    s.need(len(held) == 1, "the request is on its way", len(held))
    check("23 no answer: it says that they are kept", "could not sign out" in p.says().lower() and "still in this browser" in p.says(), p.says())
    p.seen.clear()
    held[0].continue_(); p.watch(6)
    check("23 the late yes deletes nothing", p.copies() == ["Budget-notes", "Letter"], p.copies())
    check("23 the page stays and says what is the case", "/docs" in first.url and not p.signed_in()
          and "you are signed out. your unsent changes are still in this browser" in p.says().lower(), (first.url, p.says()))
    s.shot(f"{br}-23-late-yes-two-documents")


def twenty_four(p, s):
    letter = p.make("Letter")
    p.doc("Letter")
    p.offline("earlier words")
    s.pg.close(run_before_unload=False)
    p.doc("Letter")
    s.need("save:unsent-send" in p.targets() and p.copies() == ["Letter"], "the earlier copy is offered", sorted(p.targets())[:60])
    p.sign_out()
    s.shot(f"{br}-24-earlier-copy")
    s.need('"Letter' in p.window(), "it asks", p.window())
    p.press("Cancel", 1)
    check("24 Stay sends the earlier copy", s.wait_for(lambda: p.copies() == [], 40), p.copies())
    check("24 it doesn't say to open the document that is open", 'open "letter' not in p.says().lower(), p.says())
    check("24 the words are on the server", "earlier words" in words_of(s, letter), words_of(s, letter)[-300:])


def twenty_five(p, s):
    letter = p.make("Letter")
    p.doc("Letter")
    p.offline("earlier words")
    s.pg.close(run_before_unload=False)
    pg = p.doc("Letter")
    p.offline("newer words")
    p.sign_out()
    s.need('"Letter' in p.window(), "it asks", p.window())
    p.press("Cancel", 1)
    check("25 offline: Stay says that the earlier ones are still here", 'other unsent changes to "letter' in p.says().lower(), p.says())
    pg.unroute("**/api/files/**")
    s.need(s.wait_for(lambda: "save:unsent-send" in p.targets() and p.shell().get("saved") == "saved", 90), "online again", (p.shell().get("saved"), p.says()))
    check("25 the new words are sent", "newer words" in words_of(s, letter), words_of(s, letter)[-300:])
    p.sign_out(); p.press("Cancel", 1)
    check("25 online: Stay sends the earlier copy", s.wait_for(lambda: p.copies() == [], 60), (p.copies(), p.says()))
    check("25 the new words are not written over", "newer words" in words_of(s, letter), words_of(s, letter)[-300:])
    rows = s.ctx.request.get(base + "/api/files").json()
    rows = rows if isinstance(rows, list) else rows.get("files", [])
    beside = [f for f in rows if str(f.get("name", "")).startswith("Letter-") and "conflicted copy" in f["name"]]
    check("25 the earlier ones are in a copy beside it", any("earlier words" in words_of(s, f["id"]) for f in beside), beside)


def log_in(s, who, password):
    s.ctx.request.post(base + "/api/login", data=json.dumps({"username": who, "password": password}), headers={"content-type": "application/json"})


def log_out(s):
    s.ctx.request.post(base + "/api/logout", data="{}", headers={"content-type": "application/json"})


def asks_who(pg):
    """The page's own questions to the server who is signed in, as they are sent."""
    asks = []
    pg.on("request", lambda r: asks.append(1) if r.url.endswith("/api/info") else None)
    return asks


def hears_only(pg, *answers):
    """No answer reaches the page but these: it doesn't hear by chance who is signed in."""
    pg.unroute("**/api/**")
    pg.route("**/api/**", lambda r: r.fallback() if r.request.url.endswith(answers) else r.abort())


def twenty_six(p, s):
    p.make("Letter")
    p.doc("Letter")
    p.offline("ada's words")
    s.pg.close(run_before_unload=False)
    pg = p.tab("/?test", app="drive")
    p.sign_out()
    s.need('"Letter' in p.window(), "it asks", p.window())
    # Bob signs in while the window is open: this page doesn't know it yet.
    log_in(s, "bob", "bobspassword")
    p.press("Sign out", 6)

    def refused(what, says, also=True):
        who = json.dumps(s.ctx.request.get(base + "/api/info").json())
        windows = [t for t in p.targets() if t.startswith("signout:")]
        check(f"26 {what}", also and "bob" in who and p.copies() == ["Letter"] and not windows and says in p.says().lower(),
              (who[:80], p.copies(), windows, p.says()))
        if windows:  # so that the next check sees only its own
            p.press("Cancel")

    refused("bob stays signed in, ada's copy is there, and it says whose page it is", "this page belongs to ada")
    s.shot(f"{br}-26-somebody-else-signed-in")
    s.need(pg.evaluate("fetch('/api/info').then(r => r.headers.get('x-starbase-person'))") == "bob", "the page hears of bob")
    p.sign_out()
    refused("the page has heard of him: no window", "this page belongs to ada")
    hears_only(pg, "/api/logout", "/api/info")
    asks = asks_who(pg)
    p.sign_out()
    refused("once more: it asks the server first, and no window opens", "this page belongs to ada", asks)
    hears_only(pg, "/api/logout")
    p.sign_out()
    refused("no answer to that: no window, nothing deleted, and it says so", "could not sign out")
    s.shot(f"{br}-26-no-answer")
    log_out(s)
    hears_only(pg, "/api/logout", "/api/info")
    p.sign_out()
    check("26 bob has left: the window opens at the first try", "signout:Sign out" in p.targets(), p.says())
    p.press("Sign out", 6)
    check("26 and ada's copy goes", p.copies() == [], (p.copies(), p.says()))


def twenty_nine(p, s):
    p.make("Letter")
    for app in ("docs", "slides"):
        pg = p.doc("Letter") if app == "docs" else p.tab(None, app="slides")
        hears_only(pg, "/api/logout", "/api/info")
        log_in(s, "bob", "bobspassword")
        p.sign_out(); p.watch(2)
        s.need("this page belongs to ada" in p.says().lower() and p.signed_in(), "refused", p.says())
        asks = asks_who(pg)
        p.sign_out(); p.watch(2)
        check(f"29 {app}: bob is still there: it asks, and says it again", asks and "this page belongs to ada" in p.says().lower() and p.signed_in(),
              (len(asks), p.says()))
        log_in(s, "ada", "adapassword")
        p.seen.clear()
        p.sign_out(); p.watch(4)
        check(f"29 {app}: ada is back: signed out at once", p.seen == ["logout"] and not p.signed_in(), (p.seen, p.says()))
        log_in(s, "ada", "adapassword")
        pg.close(run_before_unload=False)


def closed_copy(p, s, words, name="Letter"):
    """Words of a visit that is over, kept in the browser and nowhere else."""
    p.doc(name)
    p.offline(words)
    # `no_files` ends while the tab closes: a retry at that moment reached the server. This lasts as long as the page.
    s.pg.evaluate("() => { window.fetch = () => Promise.reject(new TypeError('no network')); }")
    s.pg.close(run_before_unload=False)
    time.sleep(1)
    now = words_of(s, p.made[name])
    s.need("<w:document" in now and words not in now, "the words are not on the server", now[-300:])


def twenty_seven(p, s):
    letter = p.make("Letter"); p.make("Budget-notes")
    closed_copy(p, s, "whose words")
    pg = p.tab("/?test", app="drive")
    moved = pg.evaluate("""() => { const k = Object.keys(localStorage).find(k => k.startsWith('starbase.unsent.docs//account/'));
        const to = 'starbase.unsent.docs/ada/' + k.split('/').slice(-2).join('/');
        localStorage.setItem(to, localStorage.getItem(k)); localStorage.removeItem(k); return to; }""")
    pg.close()
    there = lambda: moved in s.pg.evaluate("Object.keys(localStorage)") and "save:unsent-send" in p.targets()
    for other in (False, True):
        how = "another document is unsent too" if other else "nothing else is unsent"
        if other:
            closed_copy(p, s, "about money", "Budget-notes")
        p.doc("Letter")
        s.need(there(), "it is offered", sorted(p.targets())[:60])
        p.sign_out()
        s.shot(f"{br}-27-under-a-username-{other}")
        s.need("only under your username" in p.window(), "it asks", p.window())
        p.press("Cancel", 12)
        check(f"27 {how}: Stay sends nothing", "whose words" not in words_of(s, letter), words_of(s, letter)[-300:])
        check(f"27 {how}: it is still offered", there(), p.copies())
        s.pg.close(run_before_unload=False)
        p.tab("/?test", app="drive")


def twenty_eight(p, s):
    letter = p.make("Letter")
    closed_copy(p, s, "the first words")
    closed_copy(p, s, "the second words")
    pg = p.doc("Letter")
    kept = lambda: pg.evaluate("Object.keys(localStorage).filter(k => k.startsWith('starbase.unsent.')).length")
    s.need(kept() == 2, "two earlier copies", kept())
    p.sign_out(); p.press("Cancel", 1)
    check("28 the other one is named as still here", 'other unsent changes to "letter' in p.says().lower(), p.says())
    s.need(s.wait_for(lambda: kept() < 2, 60), "one is sent", p.says())
    p.watch(8)
    check("28 one is sent, the other is still offered", kept() == 1 and "save:unsent-send" in p.targets(), kept())
    check("28 the newest one", "the second words" in words_of(s, letter), words_of(s, letter)[-300:])


CASES = (one, two, three, four, five, six, seven, eight, nine, ten, eleven, twelve, thirteen, fourteen, fifteen,
         sixteen, seventeen, eighteen, nineteen, twenty, twenty_one, twenty_two,
         twenty_three, twenty_four, twenty_five, twenty_six, twenty_seven, twenty_eight, twenty_nine)
for n, case in enumerate(CASES, 1):
    if only and str(n) not in only:
        continue
    with U.Session(br, base=base, outdir="shots", theme="dark" if n == 2 else "light") as s:
        if n > 15:
            try:
                case(Docs(s), s)
            except Exception as e:  # one case that can't go on doesn't hide the next
                check(f"{n} goes on to its end", False, f"{type(e).__name__}: {str(e).splitlines()[0] if str(e) else ''}")
            continue
        case(Page(s, {8: "docs", 11: "sheets", 12: "sheets", 15: "sheets"}.get(n, "slides")), s)
print(f"{ran} checks, " + ("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails or not ran else 0)
