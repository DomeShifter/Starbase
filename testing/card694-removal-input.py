#!/usr/bin/env python3
"""Card 694: an owner removes somebody in People, with real clicks and keys.

 keep   the window says what this person has; Enter and Escape remove nobody; Remove with the switch off leaves the public link
        open; the last window says so, and "Open folder" shows the folder with their file.
 end    the same with the switch on: the public link is closed, and the last window says so.
 lost   the server removes them but its answer never arrives: the page looks and says that there is no account any more.
 down   the request never arrives: the window doesn't say that nobody was removed or that somebody was, and they are still there.
 wait   WAITING=name: a folder of that name without an account is on the server: it is listed, put away, and gone from the list.
 shots  pictures of the windows, light and dark (some answers changed on their way to the page).
Args: [SCENARIOS comma].  SBK_BROWSER = chromium or firefox.  Run by starbase-browser-kit."""
import http.cookiejar, json, os, secrets, sys, urllib.error, urllib.request
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
ARGS = [x for x in sys.argv[1:] if not x.startswith("--")]
SCEN = (ARGS[0] if ARGS else "keep,end,lost,down,shots").split(",")
WAITING = ARGS[1] if len(ARGS) > 1 else ""
BR = os.environ.get("SBK_BROWSER") or "chromium"
REMOVE = "Remove…"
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

    def call(self, m, path, body=None, raw=None):
        data = raw if raw is not None else None if body is None else json.dumps(body).encode()
        rq = urllib.request.Request(self.base + path, method=m, data=data, headers={**J, "Origin": self.base})
        try:
            with self.op.open(rq, timeout=30) as r:
                return r.status, r.read()
        except urllib.error.HTTPError as e:
            return e.code, e.read()

    def ok(self, m, path, body=None, raw=None):
        r = self.call(m, path, body, raw)
        assert r[0] in (200, 201), (m, path, r[0], r[1][:200])
        return json.loads(r[1] or b"null")


def ann(base, ada):
    """Somebody with a file that has a public link, a notebook and a shared drive. Returns the username and the link's token."""
    u, p = "ann" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
    ada.ok("POST", "/api/users", {"username": u, "name": "Ann", "password": p})
    me = Api(base, u, p)
    f = me.ok("POST", f"/api/files?name=plan.csv&as_is=1&folder={u}", raw=b"a,b\n1,2\n")
    link = me.ok("POST", f"/api/files/{f['id']}/sharing", {"public": {"on": True, "expires": ""}})
    me.ok("POST", "/api/notes", {"name": "Diary"})
    me.ok("POST", "/api/drives", {"name": "Garden"})
    return u, link["public"]["token"]


def targets(s):
    return s.snapshot("targets") or {}


def said(s, text):
    return s.wait_for(lambda: shown(s, text), 20)


def shown(s, text):
    try:
        s.need_text(text, 1)
        return True
    except Exception:
        return False


def people(s):
    # A new browser asks which appearance to use, once `shots` has saved one for the account.
    if s.wait_for(lambda: "Keep the ones here" in targets(s), 3):
        s.click_text("Keep the ones here")
    s.click_text("account:avatar")
    s.need_text("People…")
    s.click_text("People…")
    s.need_text("Add")


def ask(s, user):
    s.need_text(f"people:more:{user}")
    s.click_text(f"people:more:{user}")
    s.click_text(REMOVE)
    s.need_text("people:remove:ok")


def start(s):
    ada = Api(s.base, "ada", "adapassword")
    for u in ada.ok("GET", "/api/users"):
        if u["name"] == "Ann":
            ada.call("DELETE", "/api/users?username=" + u["username"])
    user, token = ann(s.base, ada)
    sent = []
    s.pg.on("request", lambda r: r.method == "DELETE" and "/api/users?" in r.url and sent.append(r.url))
    s.sign_in("ada", "adapassword")
    s.open("drive")
    people(s)
    there = lambda: user in [u["username"] for u in ada.ok("GET", "/api/users")]
    opens = lambda: Api(s.base).call("GET", f"/api/public/{token}/download")[0] == 200
    return ada, user, sent, there, opens


def do_remove(s, end):
    with s.setup():
        ada, user, sent, there, opens = start(s)
        assert opens(), "the link opens before"
    ask(s, user)
    rec("the switch for the public links is there", said(s, "people:remove:links"), sorted(targets(s))[:60])
    for k in ("Enter", "Enter"):
        s.key(k)
    rec("Enter removes nobody", not sent and there(), sent)
    s.key("Escape")
    rec("Escape closes it and removes nobody", s.wait_for(lambda: "people:remove:ok" not in targets(s), 5) and not sent, sent)
    ask(s, user)
    s.need_text("people:remove:links")
    if end:
        s.click_text("people:remove:links")
    s.shot(f"{BR}-{'end' if end else 'keep'}-question")
    s.click_text("people:remove:ok")
    rec("removed", s.wait_for(lambda: not there(), 15))
    rec("the public link " + ("is closed" if end else "still opens"), opens() != end)
    rec("the last window has the button", said(s, "Open folder"), sorted(targets(s))[:60])
    # Only now: the browser tells of its requests while the script waits for the page.
    word = "links=end" if end else "links=keep"
    rec(f"asked once, with {word}", len(sent) == 1 and word in sent[0] and "&id=" in sent[0], sent)
    s.shot(f"{BR}-{'end' if end else 'keep'}-done")
    s.click_text("Open folder")
    went = s.wait_for(lambda: "dir=" in s.pg.url and user in s.pg.url, 15)
    s.wait_for(lambda: False, 5)
    s.shot(f"{BR}-{'end' if end else 'keep'}-opened")
    # The same address once more, now with the test hook, to read what is in it.
    s.open("drive", path=s.pg.url[len(s.base):] + "&test")
    rec("it shows the folder with the file", went and said(s, "item:plan.csv"), (s.pg.url, sorted(targets(s))[:40]))


def do_lost(s, arrives):
    with s.setup():
        ada, user, sent, there, opens = start(s)

        def lost(r):
            if r.request.method != "DELETE":
                return r.continue_()
            if arrives:
                r.fetch()
            r.abort()

        s.ctx.route("**/api/users?**", lost)
    behind = targets(s)["Close"][1]
    ask(s, user)
    s.need_text("people:remove:links")
    s.click_text("people:remove:ok")
    # The list behind has a "Close" too, much lower.
    rec("a last window comes", s.wait_for(lambda: abs(targets(s)["Close"][1] - behind) > 100, 30), targets(s).get("Close"))
    s.shot(f"{BR}-{'lost' if arrives else 'down'}")
    rec("asked once", len(sent) == 1, sent)
    rec("the account is " + ("gone" if arrives else "still there"), there() != arrives)
    s.click_text("Close")
    row = lambda: f"people:more:{user}" in targets(s)
    rec("and so says the list", s.wait_for(lambda: row() != arrives, 10))


def do_wait(s):
    with s.setup():
        ada = Api(s.base, "ada", "adapassword")
        ada.ok("GET", "/api/files")  # the server looks through its folders: one just made there is listed after that
        assert WAITING in ada.ok("GET", "/api/users/removal")["folders"], "a folder without an account"
        s.sign_in("ada", "adapassword")
        s.open("drive")
        people(s)
    put = f"people:put-away:{WAITING}"
    s.scroll_to(put)
    s.shot(f"{BR}-waiting")
    s.click_text(put)
    s.need_text("people:put-away:ok")
    # Sentences are painted, so the script can't read them: they are in the picture and in removal_words_tests.rs.
    s.shot(f"{BR}-put-question")
    s.click_text("people:put-away:ok")
    rec("put away", s.wait_for(lambda: WAITING not in ada.ok("GET", "/api/users/removal")["folders"], 15))
    rec("the last window has the button", said(s, "Open folder"))
    s.shot(f"{BR}-put-done")
    s.click_text("Close")
    rec("gone from the list", s.wait_for(lambda: put not in targets(s), 10))
    s.click_text("Close")
    folder = f"Removed – {WAITING}"
    rec("the folder is in Drive without loading the page again", s.wait_for(lambda: any(folder in t for t in targets(s)), 40), sorted(targets(s))[:60])


def do_shots(s):
    with s.setup():
        ada, user, _, _, _ = start(s)
        s.click_text("Close")
        names = ["Accounting", "Board", "Garden", "Plans", "Summer party", "Trips", "Yearbook"]
        big = {"notebooks": 12, "albums": 3, "album_pictures_left": 40, "links": 4, "links_in_bin": 2, "drives": 2, "drives_left": {"names": names, "to": "ada", "to_name": "Ada"}}
        how = {"look": big, "remove": None, "gone": False, "waits": []}

        def look(r):
            if r.request.method == "DELETE":
                return r.fulfill(status=how["remove"][0], json=how["remove"][1])
            a = r.fetch()
            r.fulfill(response=a, json={**a.json(), **how["look"]})

        def everybody(r):
            a = r.fetch()
            r.fulfill(response=a, json=[u for u in a.json() if not (how["gone"] and u["username"] == user)])

        def waiting(r):
            r.fulfill(status=200, json={"folders": how["waits"]})

        # "Put away" while another owner has the files already.
        other = {"username": "olga", "name": "Olga"}
        put = {"ok": True, "to": other, "folder": None, "folder_of": other, "bin_to": ["olga"], "stayed": ["1 deleted item"], "albums": 2,
               "album_pictures_left": 1, "albums_names_off": 1}
        s.ctx.route("**/api/users/removal?folder=*", lambda r: r.fulfill(status=200, json=put))
        s.ctx.route("**/api/users/removal?username=*", look)
        s.ctx.route("**/api/users?username=*", look)
        s.ctx.route("**/api/users", everybody)
        s.ctx.route("**/api/users/removal", waiting)
        s.pg.set_viewport_size({"width": 1200, "height": 800})
    done = {"ok": True, "folder": f"ada/Removed – {user}", "bin_to": ["ada"], "notebooks": 12, "albums": 3, "album_pictures_left": 40,
            "albums_names_off": 1, "drives_left": 7, "drives_to": {"username": "ada", "name": "Ada"}}
    half = "The account is removed, but their files and shares may not all be put away yet. "
    for dark in (False, True):
        ada.ok("POST", "/api/me/appearance", {"scheme": "dark" if dark else "light"})
        s.ensure_theme(dark)
        t = f"{BR}-{'dark' if dark else 'light'}"

        def window(name, remove, gone, waits, look=big):
            how.update(look=look, remove=remove, gone=False, waits=[])
            people(s)
            s.need_text(f"people:more:{user}")
            ask(s, user) if look is big else (s.click_text(f"people:more:{user}"), s.click_text(REMOVE))
            if look is big:
                s.need_text("people:remove:links")
                if name.startswith("F"):
                    s.shot(f"{t}-B")
                how.update(gone=gone, waits=waits)
                s.click_text("people:remove:ok")
            s.pg.wait_for_timeout(2500)
            s.shot(f"{t}-{name}")
            s.click_text("Close")
            s.pg.wait_for_timeout(500)
            if waits:
                s.pg.wait_for_timeout(1000)
                s.scroll_to(f"people:put-away:{waits[0]}")
                s.shot(f"{t}-H-list")
                s.click_text(f"people:put-away:{waits[0]}")
                s.need_text("people:put-away:ok")
                s.shot(f"{t}-H")
                s.click_text("people:put-away:ok")
                rec("the question is answered", s.wait_for(lambda: "people:put-away:ok" not in targets(s), 20))
                s.pg.wait_for_timeout(2500)  # "Files: in Olga's Drive" is painted: see the picture
                rec("no button to a folder of somebody else", not shown(s, "Open folder"))
                s.shot(f"{t}-H-other")
                s.click_text("Close")
                s.pg.wait_for_timeout(500)
            s.click_text("Close")
            s.pg.wait_for_timeout(500)

        window("F", (200, done), True, [])
        window("G", (400, {"error": half + "Public links to Ann's files have stopped. “stuck.jpg” couldn't be moved to your Bin."}), True, [user, "carl", "dora", "erik"])
        window("E", (400, {"error": "Something is being copied or moved from or to their folder. Wait until that is done, then try again."}), False, [])
        window("D", None, False, [], {"why": "A server folder is still connected inside Ann's folder. Take it out of the server's Docker settings, then delete the folder “starbase-mounts” in Ann's folder on the server (only empty folders may be left in it) and try again."})
    rec("pictures made", True)


for scen in SCEN:
    print("==", scen, flush=True)
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        try:
            {"keep": lambda s: do_remove(s, False), "end": lambda s: do_remove(s, True), "lost": lambda s: do_lost(s, True), "down": lambda s: do_lost(s, False), "wait": do_wait, "shots": do_shots}[scen](s)
        except Exception as e:
            rec(f"{scen} runs to its end", False, repr(e))
print("SUMMARY", BR, f"{sum(res)}/{len(res)}", flush=True)
sys.exit(0 if res and all(res) else 1)
