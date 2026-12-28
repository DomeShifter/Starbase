#!/usr/bin/env python3
"""Card 689: somebody forgot their password and the owner sets a new one in People, with real clicks and keys.

 set    the owner's own row has no "⋮"; Cancel sends nothing; a password the server refuses keeps what was typed; the new
        one goes in the body of one request, never in an address. After it: the old password and the person's desktop app are
        refused, the new password signs in, the next window is empty.
        The person has a spreadsheet open elsewhere and types on: the page asks to sign in again and says that what is on it
        is kept, takes the new password, and saves the typing once.
 ended  the owner's own sign-in ends while the window is open: the page asks to sign in again, nothing is set, and what was
        typed is not on the page any more (somebody else may sign in there).
 lost   the server sets it but its answer never arrives: the window says that it may have been saved.
 away   while the answer is on its way, Cancel and Escape leave the window as it is; the answer closes it, one request was sent.
 renew  the owner's single sign-on session ended but can be renewed (the server's answer changed on the way to the page): the
        window says to close both windows, no sign-in box comes, and once they are closed the page goes to renew.
 remove Remove is in the "⋮" and asks: Cancel keeps the person, Remove removes them.
 only   the page of a server with single sign-on only (its answers changed on the way to the page): no "Set a new password…"
        for a member, but for another owner's row it is there.
 shots  pictures of the row, the menu, the window and a refusal, light and dark, 1200 and 1600 px wide.
Args: [SCENARIOS comma].  SBK_BROWSER = chromium or firefox.  Run by starbase-browser-kit."""
import http.cookiejar, json, os, secrets, sys, time, urllib.error, urllib.request
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
SCEN = (ARGS[0] if ARGS else "set,ended,lost,away,renew,remove,only,shots").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
SET, REMOVE = "Set a new password…", "Remove…"
res = []


def rec(what, ok, d=""):
    res.append(bool(ok))
    print(("PASS " if ok else "FAIL ") + f"[{BR}] {what}", "" if ok else str(d)[:400], flush=True)


class Api:
    """Somebody's requests outside the browser."""

    def __init__(self, base, user=None, pw=None):
        self.base, self.op = base, urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        if user:
            assert self.call("POST", "/api/login", {"username": user, "password": pw})[0] == 200, user

    def call(self, m, path, body=None, headers=None):
        rq = urllib.request.Request(self.base + path, method=m, data=None if body is None else json.dumps(body).encode(), headers={**J, "Origin": self.base, **(headers or {})})
        try:
            with self.op.open(rq, timeout=30) as r:
                return r.status, r.read()
        except urllib.error.HTTPError as e:
            return e.code, e.read()

    def ok(self, m, path, body=None):
        r = self.call(m, path, body)
        assert r[0] in (200, 201), (m, path, r[0], r[1][:200])
        return json.loads(r[1] or b"null")


def login(base, user, pw):
    return Api(base).call("POST", "/api/login", {"username": user, "password": pw})[0]


def person(base, ada, tag):
    u, p = tag + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
    ada.ok("POST", "/api/users", {"username": u, "name": tag.capitalize(), "password": p})
    return u, p


def device(base, u, p):
    """A desktop app of `u`: its requests' status."""
    me = Api(base, u, p)
    start = me.ok("POST", "/api/devices/start", {"name": "Desktop"})
    me.ok("POST", "/api/devices/approve", {"code": start["user_code"], "allow": True})
    token = me.ok("POST", "/api/devices/poll", {"device_code": start["device_code"]})["token"]
    return lambda: Api(base).call("GET", "/api/files", headers={"authorization": "Bearer " + token})[0]


def targets(s):
    return s.snapshot("targets") or {}


def people(s):
    s.click_text("account:avatar")
    s.click_text("People…")
    s.need_text("Add")


def more(s, user):
    s.need_text(f"people:more:{user}")
    s.click_text(f"people:more:{user}")


def window(s, user):
    more(s, user)
    s.click_text(SET)
    s.need_text("people:new-password")
    time.sleep(0.8)


def tidy(ada):
    """People of earlier runs would push the rows out of the window."""
    for u in ada.ok("GET", "/api/users"):
        if u["name"] in ("Ben", "Olga", "Zoe"):
            ada.call("DELETE", "/api/users?username=" + u["username"])


def owner_page(s):
    ada = Api(s.base, "ada", "adapassword")
    tidy(ada)
    sent, urls = [], []

    def seen(r):
        urls.append(r.url)
        if r.url.endswith("/api/users/password"):
            sent.append(json.loads(r.post_data))

    s.pg.on("request", seen)
    s.sign_in("ada", "adapassword")
    return ada, sent, urls


def do_set(s):
    with s.setup():
        ada, sent, urls = owner_page(s)
        bu, bp = person(s.base, ada, "ben")
        zu, _ = person(s.base, ada, "zoe")
        app = device(s.base, bu, bp)
        assert app() == 200, "the desktop app works before"
        ben = Api(s.base, bu, bp)
        fid = ben.ok("POST", f"/api/new?kind=sheet&name=c689-{secrets.token_hex(3)}&folder=&token=t{secrets.token_hex(6)}")["id"]
        has = lambda who, w: w.encode() in unzip(who.call("GET", f"/api/files/{fid}")[1])
        # Ben's own computer: another browser context.
        owner, ctx = s.pg, s.b.new_context(viewport={"width": 1280, "height": 800})
        assert ctx.request.post(s.base + "/api/login", data=json.dumps({"username": bu, "password": bp}), headers=J).status == 200
        theirs = s.pg = ctx.new_page()
        s.open("sheets", path=f"/?file={fid}&test")
        s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", 30)
        s.click_xy(400, 330)
        theirs.keyboard.type("beforeit", delay=40)
        theirs.keyboard.press("Enter")
        assert s.wait_for(lambda: has(ben, "beforeit"), 40), "Ben's typing is saved before"
        theirs.evaluate("window.__same = 1")
        s.pg = owner
        owner.bring_to_front()
        s.open("drive")
        people(s)
        s.need_text(f"people:more:{bu}")
    rec("the owner's own row has no menu", "people:more:ada" not in targets(s), list(targets(s))[:60])
    new = "new-" + secrets.token_hex(6)
    window(s, bu)
    owner.keyboard.type(new, delay=30)
    s.click_text("Cancel")
    time.sleep(1)
    rec("Cancel closes the window and sends nothing", not sent and "people:new-password" not in targets(s), sent)
    window(s, bu)
    owner.keyboard.type("abc", delay=40)
    owner.keyboard.press("Enter")
    rec("a short one is sent and refused", s.wait_for(lambda: len(sent) == 1, 10) and sent[0]["password"] == "abc", len(sent))
    time.sleep(1.5)
    rec("the window stays", "people:new-password" in targets(s))
    s.shot(f"{BR}-refused")
    rec("nothing changed for them", login(s.base, bu, bp) == 200 and app() == 200)
    owner.keyboard.type(new, delay=30)
    owner.keyboard.press("Enter")
    rec("typing goes on behind what was there, sent once", s.wait_for(lambda: len(sent) == 2, 10) and sent[1] == {"username": bu, "password": "abc" + new}, len(sent))
    # Ben types on while it happens: his page may already know, or not yet.
    theirs.keyboard.type("afterit", delay=10)
    theirs.keyboard.press("Enter")
    rec("the window closes", s.wait_for(lambda: "people:new-password" not in targets(s), 10))
    time.sleep(1)
    s.shot(f"{BR}-done")
    new = "abc" + new
    rec("the old password is refused", login(s.base, bu, bp) != 200)
    rec("the new password signs in", login(s.base, bu, new) == 200)
    rec("their desktop app is disconnected", app() == 401, app())
    rec("the password is in no address", not [u for u in urls if new in u or "abcnew" in u])
    window(s, zu)
    owner.keyboard.press("Enter")
    time.sleep(1)
    rec("the next person's window is empty: Enter sends nothing", len(sent) == 2, len(sent))
    s.click_text("Cancel")
    # Ben's page, still open.
    s.pg = theirs
    theirs.bring_to_front()
    box = lambda: theirs.evaluate("(() => { const e = document.getElementById('ss_signin_back'); return e && getComputedStyle(e).display !== 'none' ? e.innerText.replace(/\\s+/g, ' ') : ''; })()")
    rec("their open page asks to sign in again and keeps the typing", s.wait_for(lambda: "saved on this page is kept" in box(), 70), box())
    s.shot(f"{BR}-their-page")
    again = Api(s.base, bu, new)
    rec("not saved while signed out", not has(again, "afterit"))

    def in_box(p):
        theirs.fill("#ss_username", bu)
        theirs.fill("#ss_password", p)
        theirs.click("#ss_signin_go")

    in_box(bp)
    time.sleep(3)
    rec("the box refuses the old password", box() != "")
    in_box(new)
    rec("the box takes the new one", s.wait_for(lambda: not box(), 20), box())
    rec("what they typed is saved", s.wait_for(lambda: has(again, "afterit"), 45), s.snapshot("saveStatus"))
    rec("on the same page, not loaded again", theirs.evaluate("window.__same") == 1)
    s.pg = owner
    ctx.close()


def unzip(b):
    import io, zipfile
    try:
        z = zipfile.ZipFile(io.BytesIO(b))
        return b"\n".join(z.read(n) for n in z.namelist())
    except zipfile.BadZipFile:
        return b


def do_ended(s):
    with s.setup():
        ada, sent, _ = owner_page(s)
        bu, bp = person(s.base, ada, "ben")
        s.open("drive")
        people(s)
        window(s, bu)
        new = "new-" + secrets.token_hex(6)
        s.pg.keyboard.type(new, delay=30)
        s.ctx.clear_cookies()
    s.pg.keyboard.press("Enter")
    shown = lambda: s.pg.is_visible("#ss_username")
    rec("the owner's page asks to sign in again", s.wait_for(shown, 30))
    rec("nothing changed for them", login(s.base, bu, bp) == 200)
    s.pg.fill("#ss_username", "ada")
    s.pg.fill("#ss_password", "adapassword")
    s.pg.click("#ss_signin_go")
    s.wait_for(lambda: not shown() and targets(s), 30)
    time.sleep(2)
    rec("the window and what was typed are gone", "people:new-password" not in targets(s), list(targets(s))[:40])
    s.shot(f"{BR}-back")
    people(s)
    window(s, bu)
    n = len(sent)
    s.pg.keyboard.press("Enter")
    time.sleep(1)
    rec("opened again it is empty", len(sent) == n, len(sent) - n)
    s.pg.keyboard.type(new, delay=30)
    s.pg.keyboard.press("Enter")
    rec("and works", s.wait_for(lambda: login(s.base, bu, new) == 200, 15))


def do_lost(s):
    with s.setup():
        ada, _, _ = owner_page(s)
        bu, bp = person(s.base, ada, "ben")
        s.open("drive")
        people(s)

        def lost(r):
            r.fetch()
            r.abort()

        s.ctx.route("**/api/users/password", lost)
    window(s, bu)
    new = "new-" + secrets.token_hex(6)
    s.pg.keyboard.type(new, delay=30)
    s.pg.keyboard.press("Enter")
    rec("the server did set it", s.wait_for(lambda: login(s.base, bu, new) == 200, 15))
    time.sleep(1.5)
    rec("the window stays", "people:new-password" in targets(s))
    s.shot(f"{BR}-lost")


def do_away(s):
    with s.setup():
        ada, sent, _ = owner_page(s)
        bu, _ = person(s.base, ada, "ben")
        s.open("drive")
        people(s)
        held = []
        s.ctx.route("**/api/users/password", lambda r: held.append(r))
    window(s, bu)
    new = "new-" + secrets.token_hex(6)
    s.pg.keyboard.type(new, delay=30)
    s.pg.keyboard.press("Enter")
    s.wait_for(lambda: held, 10)
    s.click_text("Cancel")
    for _ in range(3):
        s.key("Escape")
    time.sleep(1)
    rec("on its way: the window stays", "people:new-password" in targets(s))
    s.shot(f"{BR}-away")
    held[0].continue_()
    rec("the answer closes it", s.wait_for(lambda: "people:new-password" not in targets(s), 15))
    rec("one request, and the password works", len(sent) == 1 and login(s.base, bu, new) == 200, len(sent))


def do_renew(s):
    with s.setup():
        ada, _, urls = owner_page(s)
        bu, _ = person(s.base, ada, "ben")
        s.open("drive")
        people(s)
        s.ctx.route("**/api/users/password", lambda r: r.fulfill(status=401, json={"error": "please sign in", "renew": True}))
        s.ctx.route("**/api/oidc/login*", lambda r: r.fulfill(status=200, body="renewing"))
    window(s, bu)
    s.pg.keyboard.type("new-" + secrets.token_hex(6), delay=30)
    s.pg.keyboard.press("Enter")
    time.sleep(6)
    went = lambda: [u for u in urls if "/api/oidc/login?silent=1" in u]
    rec("the window stays, without a sign-in box", "people:new-password" in targets(s) and not s.pg.is_visible("#ss_username") and not went(), went())
    s.shot(f"{BR}-renew")
    s.click_text("Cancel")
    time.sleep(1)
    s.click_text("Close")
    rec("both windows closed: the page goes to renew the sign-in", s.wait_for(went, 30), urls[-5:])


def do_remove(s):
    with s.setup():
        ada, _, _ = owner_page(s)
        bu, _ = person(s.base, ada, "ben")
        s.open("drive")
        people(s)
    there = lambda: bu in [u["username"] for u in ada.ok("GET", "/api/users")]
    more(s, bu)
    s.click_text(REMOVE)
    s.need_text("people:remove:ok")
    s.shot(f"{BR}-remove")
    s.click_text("people:remove:cancel")
    time.sleep(1)
    rec("Cancel keeps the person", there() and f"people:more:{bu}" in targets(s))
    more(s, bu)
    s.click_text(REMOVE)
    s.click_text("people:remove:ok")
    rec("Remove removes the person", s.wait_for(lambda: not there(), 10))
    rec("and the row goes", s.wait_for(lambda: f"people:more:{bu}" not in targets(s), 10))


def do_only(s):
    with s.setup():
        ada, _, _ = owner_page(s)
        (bu, _), (ou, _) = person(s.base, ada, "ben"), person(s.base, ada, "olga")

        def info(r):
            a = r.fetch()
            v = a.json()
            v["sso"] = {"label": "Sign in with SSO", "only": True, "linked": False, "password": True}
            r.fulfill(response=a, json=v)

        def users(r):
            a = r.fetch()
            r.fulfill(response=a, json=[{**u, "owner": u["owner"] or u["username"] == ou} for u in a.json()])

        s.ctx.route("**/api/info", info)
        s.ctx.route("**/api/users", users)
        s.open("drive")
        people(s)
    more(s, bu)
    s.need_text(REMOVE)
    rec("a member's row has Remove only", SET not in targets(s))
    s.shot(f"{BR}-only")
    s.key("Escape")
    more(s, ou)
    s.need_text(SET)
    rec("another owner's row has the password only", REMOVE not in targets(s))
    s.key("Escape")


def do_shots(s):
    with s.setup():
        ada, _, _ = owner_page(s)
        ada.ok("POST", "/api/users", {"username": "zoe" + secrets.token_hex(3), "name": "Zoe", "password": "pw-" + secrets.token_hex(8)})
        bu, bp = person(s.base, ada, "ben")
        device(s.base, bu, bp)
        s.open("drive")
    for w, h in ((1200, 800), (1600, 900)):
        s.pg.set_viewport_size({"width": w, "height": h})
        for dark in (False, True):
            # The scheme goes with the account.
            ada.ok("POST", "/api/me/appearance", {"scheme": "dark" if dark else "light"})
            s.ensure_theme(dark)
            t = f"{BR}-{w}-{'dark' if dark else 'light'}"
            people(s)
            s.need_text(f"people:more:{bu}")
            s.shot(t + "-1-people")
            more(s, bu)
            s.need_text(SET)
            s.shot(t + "-2-menu")
            s.click_text(SET)
            s.need_text("people:new-password")
            s.pg.keyboard.type("short", delay=30)
            time.sleep(1)
            s.shot(t + "-3-window")
            s.click_text("people:new-password:show")
            s.click_text("Set password")
            time.sleep(1.5)
            s.shot(t + "-4-refused")
            s.click_text("Cancel")
    rec("pictures made", True)


for scen in SCEN:
    print("==", scen, flush=True)
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        try:
            {"set": do_set, "ended": do_ended, "lost": do_lost, "away": do_away, "renew": do_renew, "remove": do_remove, "only": do_only, "shots": do_shots}[scen](s)
        except Exception as e:
            rec(f"{scen} runs to its end", False, repr(e))
print("SUMMARY", BR, f"{sum(res)}/{len(res)}", flush=True)
sys.exit(0 if res and all(res) else 1)
