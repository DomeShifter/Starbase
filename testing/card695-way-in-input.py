#!/usr/bin/env python3
"""Card 695: the owner forgot the password and gets back in with a code made on the server, with real clicks and keys.

 way    signed out: "Use a code from the server" opens the code box and "Back to sign in" leaves it; a wrong code and a short
        password are refused and what was typed stays; the code from `starsheets-server way-in` and a new password sign in.
        The old password is refused, the code doesn't work again.
 keeps  a spreadsheet with typing that isn't saved, the sign-in ended: the code box signs in on the same page and the typing
        is saved.
 link   the account has a single sign-on link (added to the server's answers on the way to the page): the page says who
        else can open the account, also after loading again; Remove link sends one request; Continue goes on.
 only   a server with single sign-on only: the code box is there and takes a code.
 lost   the answer to the right code is cut off: the page says that the new password may work, and it does.
 noname a link without a name: no empty name; signed out meanwhile, the notice is gone.
 shots  the sign-in page, the code box with a refusal, and the notice, 1200 wide, light and dark.
Args: [SCENARIOS comma].  SBK_BROWSER = chromium or firefox.  Run by starbase-browser-kit."""
import json, os, re, secrets, subprocess, sys, time, urllib.error, urllib.request
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
SCEN = (ARGS[0] if ARGS else "way,keeps,link,only,lost,noname,shots").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
OLD = "adapassword"
LINK = {"provider": "Example ID", "who": "ada@example.com"}
res = []


def rec(what, ok, d=""):
    res.append(bool(ok))
    print(("PASS " if ok else "FAIL ") + f"[{BR}] {what}", "" if ok else str(d)[:400], flush=True)


def call(s, path, body, cookie=""):
    rq = urllib.request.Request(s.base + path, data=json.dumps(body).encode(), headers={"content-type": "application/json", "Origin": s.base, "Cookie": cookie})
    try:
        with urllib.request.urlopen(rq, timeout=30) as r:
            return r.status, (r.headers.get("set-cookie") or "").split(";")[0]
    except urllib.error.HTTPError as e:
        return e.code, ""


def code(s):
    """The real command, beside the running server."""
    out = subprocess.run(["docker", "exec", f"sstest{int(s.base.rsplit(':', 1)[1]) - 3100}", "/app/starsheets-server", "way-in"], capture_output=True, text=True, timeout=60)
    assert out.returncode == 0, out.stderr
    return out.stdout.splitlines()[0].rsplit(" ", 1)[1]


def restore(s, new):
    """The test account's own password back, for the next run."""
    st, cookie = call(s, "/api/login", {"username": "ada", "password": new})
    if st == 200:
        assert call(s, "/api/me", {"current_password": new, "password": OLD}, cookie)[0] == 200


def words(s):
    return s.pg.evaluate("(() => { const e = document.getElementById('ss_signin_back'); return e && getComputedStyle(e).display !== 'none' ? e.innerText.replace(/\\s+/g, ' ') : ''; })()")


def enter(s, c, pw, again=None):
    for box, text in (("#ss_way_code", c), ("#ss_way_password", pw), ("#ss_way_again", pw if again is None else again)):
        s.pg.click(box)
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type(text, delay=20)
    s.pg.keyboard.press("Enter")


def known(s):
    """An earlier run that was stopped may have left another password."""
    if call(s, "/api/login", {"username": "ada", "password": OLD})[0] != 200:
        assert call(s, "/api/way-in", {"code": code(s), "password": OLD})[0] == 200


def page(s):
    s.hookname = "starsheets"
    s.pg.goto(s.base + "/?test")
    s.pg.wait_for_selector("#ss_way_link", state="visible", timeout=90000)


def shown(s, text, secs=20):
    return s.wait_for(lambda: text in words(s), secs)


def do_way(s):
    new = "new-" + secrets.token_hex(6)
    with s.setup():
        page(s)
        c = code(s)
    s.pg.click("#ss_way_link")
    rec("the code box opens, without the username", s.pg.is_visible("#ss_way_code") and not s.pg.is_visible("#ss_username"), words(s))
    s.pg.click("#ss_way_back")
    rec("Back to sign in", s.pg.is_visible("#ss_username") and not s.pg.is_visible("#ss_way_code"))
    s.pg.click("#ss_way_link")
    enter(s, "ABCD-EFGH-JKLM-NPQR", new)
    rec("a wrong code is refused", shown(s, "That code isn't right or has run out."), words(s))
    rec("what was typed stays", s.pg.input_value("#ss_way_code").startswith("ABCD"))
    enter(s, c, "short")
    rec("a short password is refused", s.wait_for(lambda: "password" in s.pg.inner_text("#ss_signin_error").lower(), 20), words(s))
    enter(s, c, new, new + "x")
    rec("two passwords that differ are refused", shown(s, "The two passwords aren't the same."), words(s))
    enter(s, c.lower(), new)
    rec("the right code signs in and Drive starts", s.wait_for(lambda: s.pg.evaluate("fetch('api/info').then(r => r.json()).then(v => v.signed_in)") and not words(s) and s.snapshot("targets"), 90), words(s))
    rec("the old password is refused", call(s, "/api/login", {"username": "ada", "password": OLD})[0] == 401)
    rec("a code works once", call(s, "/api/way-in", {"code": c, "password": new + "x"})[0] == 401)
    restore(s, new)


def do_keeps(s):
    new = "new-" + secrets.token_hex(6)
    with s.setup():
        s.sign_in("ada", OLD)
        st, cookie = call(s, "/api/login", {"username": "ada", "password": OLD})
        rq = urllib.request.Request(s.base + f"/api/new?kind=sheet&name=c695-{secrets.token_hex(3)}&folder=&token=t{secrets.token_hex(6)}", method="POST", headers={"Cookie": cookie, "Origin": s.base})
        fid = json.loads(urllib.request.urlopen(rq, timeout=30).read())["id"]
        s.open("sheets", path=f"/?file={fid}&test")
        s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", 30)
        s.pg.evaluate("window.__same = 1")
        c = code(s)
    s.click_xy(400, 330)
    # Every sign-in of the account ends, the page's too, while somebody types there.
    mid = "mid-" + secrets.token_hex(6)
    rec("another device used a code", call(s, "/api/way-in", {"code": c, "password": mid})[0] == 200)
    s.pg.keyboard.type("keptit", delay=40)
    s.pg.keyboard.press("Enter")
    rec("the page asks to sign in and keeps the typing", shown(s, "saved on this page is kept", 90), words(s))
    c = code(s)
    s.pg.click("#ss_way_link")
    rec("the code box", s.pg.is_visible("#ss_way_code"), words(s))
    enter(s, c, new)
    rec("signed in, the box closes", s.wait_for(lambda: not words(s), 40), words(s))
    rec("on the same page, not loaded again", s.pg.evaluate("window.__same") == 1)
    rec("the typing is saved", s.wait_for(lambda: s.snapshot("saveStatus") == "Saved", 60), s.snapshot("saveStatus"))
    restore(s, new)


LOST = "The connection was lost. Your new password may already work: try to sign in with it first."


def linked(s, sent, link=None):
    """The answers of a server where the account has a single sign-on link."""

    def way(r):
        a = r.fetch()
        r.fulfill(response=a, json={**a.json(), "link": link or LINK} if a.status == 200 else a.json())

    def unlink(r):
        sent.append((r.request.headers.get("x-starbase-page-person"), r.request.method))
        r.fulfill(status=200, json={"ok": True})

    s.ctx.route("**/api/way-in", way)
    s.ctx.route("**/api/oidc/unlink", unlink)


SAYS = "This account also opens with Example ID: ada@example.com"


def do_link(s):
    new, sent = "new-" + secrets.token_hex(6), []
    with s.setup():
        linked(s, sent)
        page(s)
        c = code(s)
    s.pg.click("#ss_way_link")
    enter(s, c, new)
    rec("it says who else can open the account", shown(s, SAYS), words(s))
    time.sleep(8)  # the app looks every 5 s whether it is signed in again, and then starts again
    rec("and goes on saying it", SAYS in words(s), words(s))
    s.pg.reload()
    rec("also after loading again", shown(s, SAYS, 60), words(s))
    s.pg.click("#ss_done_remove")
    rec("Remove link", shown(s, "Link removed."), words(s))
    rec("one request, for the page's person", sent == [("ada", "POST")], sent)
    s.pg.click("#ss_done_go")
    rec("Continue goes on", s.wait_for(lambda: not words(s) and s.snapshot("targets"), 60), words(s))
    s.pg.reload()
    s.wait_for(lambda: s.snapshot("targets"), 60)
    rec("it doesn't come back", SAYS not in words(s) and "Link removed" not in words(s), words(s))
    restore(s, new)


def do_only(s):
    new = "new-" + secrets.token_hex(6)
    seen = []
    with s.setup():
        s.pg.on("response", lambda r: "/api/" in r.url and seen.append((r.status, r.url.split("/api/")[1][:40])))

        def info(r):
            seen.append("info asked")
            a = r.fetch()
            v = a.json()
            v["sso"] = {"label": "Sign in with SSO", "only": True, "linked": False, "password": True}
            r.fulfill(response=a, json=v)

        # A 401 that comes before the answer of api/info opens the box without the single sign-on button
        # (an older fault, not this card's): the other calls get no 401 until the box is there.
        first = re.compile(r"/api/(usage|files)")
        s.ctx.route(first, lambda r: r.fulfill(status=503, json={}))
        s.ctx.route("**/api/info", info)
        page(s)
        s.ctx.unroute(first)
        c = code(s)
    rec("no password boxes at first", not s.pg.is_visible("#ss_username"), (words(s), seen))
    s.pg.click("#ss_way_link")
    rec("only the code box", s.pg.is_visible("#ss_way_code") and s.pg.is_visible("#ss_way_go") and not s.pg.is_visible("#ss_sso"), words(s))
    enter(s, c, new)
    rec("it signs in", s.wait_for(lambda: not words(s) and s.snapshot("targets"), 90), words(s))
    restore(s, new)


def do_lost(s):
    """The server did it, and its answer never came."""
    new = "new-" + secrets.token_hex(6)
    with s.setup():
        page(s)
        c = code(s)

        def cut(r):
            r.fetch()
            r.abort()

        s.ctx.route("**/api/way-in", cut)
    s.pg.click("#ss_way_link")
    enter(s, c, new)
    rec("a lost answer: the new password may work", shown(s, LOST), words(s))
    s.ctx.unroute("**/api/way-in")
    s.pg.keyboard.press("Enter")
    rec("the second try says it too", shown(s, "That code isn't right or has run out. " + LOST), words(s))
    s.pg.click("#ss_way_back")
    for box, text in (("#ss_username", "ada"), ("#ss_password", new)):
        s.pg.click(box)
        s.pg.keyboard.type(text, delay=20)
    s.pg.keyboard.press("Enter")
    rec("and it does work", s.wait_for(lambda: not words(s) and s.snapshot("targets"), 90), words(s))
    restore(s, new)


def do_noname(s):
    """A link whose person the provider never named."""
    new = "new-" + secrets.token_hex(6)
    with s.setup():
        linked(s, [], {**LINK, "who": ""})
        page(s)
        c = code(s)
    s.pg.click("#ss_way_link")
    enter(s, c, new)
    rec("no colon without a name", shown(s, "This account also opens with Example ID Not yours?"), words(s))
    s.ctx.clear_cookies()
    s.pg.reload()
    rec("signed out meanwhile: it doesn't say signed in", s.wait_for(lambda: s.pg.is_visible("#ss_username"), 60) and "You're signed in" not in words(s), words(s))
    restore(s, new)


def do_shots(s, dark):
    new, t = "new-" + secrets.token_hex(6), f"{BR}-1200-{'dark' if dark else 'light'}"
    with s.setup():
        linked(s, [])
        s.pg.set_viewport_size({"width": 1200, "height": 800})
        page(s)
        c = code(s)
    rec("the page follows the scheme", s.pg.evaluate("document.documentElement.classList.contains('sb-dark')") == dark)
    time.sleep(1)
    s.shot(t + "-1-signin")
    s.pg.click("#ss_way_link")
    enter(s, "ABCD-EFGH-JKLM-NPQR", new)
    shown(s, "That code isn't right")
    s.shot(t + "-2-code")
    enter(s, c, new)
    rec("the notice", shown(s, SAYS), words(s))
    s.shot(t + "-3-link")
    restore(s, new)


RUN = {"way": do_way, "keeps": do_keeps, "link": do_link, "only": do_only, "lost": do_lost, "noname": do_noname}
for scen, dark in [(x, d) for x in SCEN for d in ((False, True) if x == "shots" else (False,))]:
    print("==", scen, "dark" if dark else "", flush=True)
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="dark" if dark else "light") as s:
        try:
            known(s)
            do_shots(s, dark) if scen == "shots" else RUN[scen](s)
        except Exception as e:
            rec(f"{scen} runs to its end", False, repr(e))
print("SUMMARY", BR, f"{sum(res)}/{len(res)}", flush=True)
sys.exit(0 if res and all(res) else 1)
