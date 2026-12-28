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
Args: BASE_URL --browser chromium|firefox [--shots DIR] [--only 1,5]. Needs starbase_ui.py (~/.claude/tools)."""
import os, sys, time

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
    def says(self): return str((self.state().get("bar") or {}).get("text"))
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


for n, case in enumerate((one, two, three, four, five, six, seven, eight), 1):
    if only and str(n) not in only:
        continue
    with U.Session(br, base=base, outdir="shots", theme="dark" if n == 2 else "light") as s:
        case(Page(s, "docs" if n == 8 else "slides"), s)
print(f"{ran} checks, " + ("ALL PASS" if not fails else f"{len(fails)} FAIL: {fails}"), flush=True)
sys.exit(1 if fails or not ran else 0)
