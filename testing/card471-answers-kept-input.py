#!/usr/bin/env python3
"""Cards 471, 550 and 512: after a click on Stop sharing, Save or Remove, the page says what the server really kept.
Real clicks, plain http; every person is an account made for this run, except ada (who owns the server).
a  Ada has a file's Sharing tab open; Bob, who may change the file, adds Cleo; Ada asks to stop sharing. The question names
   Cleo too, and after Yes she can't open the file; the page she has it open in is cut off. A file in a shared folder: the
   question says who keeps it through the folder. (The question's words: look at the two pictures; their test is
   panel_question_tests.rs.)
b  An album's Share window: link off and Bob out, and the request fails: the window stays with both choices and the server
   has changed nothing. Save again: both are kept.
c  Two people have the same album's Share window open and each changes somebody else: both changes are kept.
d  An account that is in an album and has a file open is removed: the open file is cut off and the album doesn't list it.
Run per browser: starbase-browser-kit run JOB testing/card471-answers-kept-input.py --browser chromium|firefox
Exit 1 on any FAIL, 3 when the test itself is broken (a control that fails)."""
import base64, json, os, secrets, shutil, sys, time
from pathlib import Path
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = sys.argv[sys.argv.index("--browser") + 1] if "--browser" in sys.argv else os.environ.get("SBK_BROWSER") or "chromium"
PNG = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
YES = "sharing:confirm:ok"
T = secrets.token_hex(3)
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + ("" if ok else f"  {str(d)[:400]}"), flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def control(ok, what, d=""):
    if not ok:
        print(f"INVALID: control: {what}  {str(d)[:600]}", flush=True)
        sys.exit(3)
    print("control " + what, flush=True)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v:
            return v
        time.sleep(0.4)
    return None


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def targets(p): return state(p).get("targets") or {}
def albums(p): return U.dig(state(p), "home", "photos", "albums", default={}) or {}
def window(p): return albums(p).get("share") or {}


def main():
    with session(browser=B, verify_theme=False) as s:
        def person(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 860})
            c.add_init_script(_store_js(False))
            _login(c, s.base, user, pw)
            return c

        def call(c, method, path, body=None, raw=None, want=(200, 201)):
            r = c.request.fetch(s.base + path, method=method, headers=J if raw is None else {}, data=json.dumps(body) if raw is None else raw)
            control(r.status in want, f"{method} {path.split('?')[0]}", (r.status, r.text()[:200]))
            return r.json() if r.status < 300 and "json" in r.headers.get("content-type", "") else None

        def shot(p, name):
            p.wait_for_timeout(700)
            f = os.path.join(s.shots, f"c471-{B}-{name}.png")
            p.screenshot(path=f)
            print("shot", f, flush=True)

        ada = person("ada", "adapassword")
        names = {n: f"{n}-{T}" for n in ("bob", "cleo", "dan", "eve")}
        who = {}
        for n, u in names.items():
            call(ada, "POST", "/api/users", {"username": u, "name": n.capitalize() + " " + T, "password": u + "-password"})
            who[n] = person(u, u + "-password")
        bob, cleo, dan, eve = (names[n] for n in ("bob", "cleo", "dan", "eve"))

        def may_open(c, fid): return c.request.get(f"{s.base}/api/files/{fid}/sharing").status == 200

        def opened(c, fid):
            """The file open in the editor, with its live connection."""
            p = c.new_page()
            s.goto(f"/?file={fid}&test", page=p)
            control(wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 90), "the file is open and live")
            return p

        def cut_off(p):
            """The page was told and disconnected: its "No access" box (the only one with a Close button here) is on screen."""
            return wait(lambda: "Close" in targets(p), 15)

        folder = call(ada, "POST", f"/api/folders?path=ada&name=c471-{T}", {})["path"]
        put = lambda name, raw, at=folder: call(ada, "POST", f"/api/files?folder={quote(at)}&name={quote(name)}&as_is=1", raw=raw)["id"]  # noqa: E731

        # a
        csv = put("Plan.csv", b"a,b\n1,2\n")
        call(ada, "POST", f"/api/files/{csv}/sharing", {"people": {bob: "edit"}})
        p = ada.new_page()
        sent = []
        p.on("request", lambda r: r.method == "POST" and "/sharing" in r.url and sent.append(r.post_data))
        s.goto("/?test", page=p)
        control(wait(lambda: f"item:c471-{T}" in targets(p)), "the folder is listed")
        U.context_menu(p, f"c471-{T}", "Open")

        def ask(name, fid):
            control(wait(lambda: f"item:{name}" in targets(p)), f"{name} is listed")
            U.context_menu(p, name, "Details")
            U.click_target(p, "details tab Sharing")
            control(wait(lambda: f"sharing:stop:{fid}" in targets(p)), f"the Sharing tab of {name}")

        ask("Plan.csv", csv)
        p.wait_for_timeout(1500)
        call(who["bob"], "POST", f"/api/files/{csv}/sharing", {"people": {cleo: "edit"}})
        control(may_open(who["cleo"], csv), "Cleo can open the file")
        q = opened(who["cleo"], csv)
        U.click_target(p, f"sharing:stop:{csv}")
        control(wait(lambda: YES in targets(p)), "the question shows")
        shot(p, "a-question")
        control("Close" not in targets(q), "Cleo's file is still open")
        U.click_target(p, YES)
        check(wait(lambda: not may_open(who["bob"], csv)), "a Bob can't open the file any more")
        check(not may_open(who["cleo"], csv), "a nor can Cleo, added while the tab was open")
        check(cut_off(q), "a the file Cleo has open is cut off")
        shot(q, "a-cleos-page")
        check(len(sent) == 1, "a one change was sent", sent)
        q.close()
        # The same question for a file that Dan also has through its folder.
        inner = call(ada, "POST", f"/api/folders?path={quote(folder)}&name=Shared-{T}", {})["path"]
        note = put("Note.csv", b"n\n", inner)
        call(ada, "POST", f"/api/files/{note}/sharing", {"people": {bob: "view"}})
        call(ada, "POST", f"/api/folders/sharing?path={quote(inner)}", {"people": {dan: "view"}})
        control(wait(lambda: f"item:Shared-{T}" in targets(p)), "the inner folder is listed")
        U.context_menu(p, f"Shared-{T}", "Open")
        ask("Note.csv", note)
        U.click_target(p, f"sharing:stop:{note}")
        control(wait(lambda: YES in targets(p)), "the question shows")
        shot(p, "a-through-the-folder")
        U.click_target(p, YES)
        check(wait(lambda: not may_open(who["bob"], note)), "a Bob is off the file")
        control(may_open(who["dan"], note), "Dan keeps it through the folder")
        p.close()

        # b
        pic = put("Dot.png", PNG)
        album = call(ada, "POST", "/api/photos/albums", {"name": f"Trip {T}", "files": [pic]})
        aid = album.get("id") or next(a["id"] for a in call(ada, "GET", "/api/photos/albums")["albums"] if a["name"] == f"Trip {T}")
        at = f"/api/photos/albums/ada/{aid}"
        call(ada, "POST", at + "/members", {"members": [[bob, "viewer"], [dan, "manager"], [eve, "viewer"]]})
        call(ada, "POST", at + "/settings", {"link": True})

        def kept():
            a = ada.request.get(s.base + at).json()
            return a.get("link"), {m["username"]: m["role"] for m in a["members"]}

        def share_window(c, shared=False):
            p = c.new_page()
            s.goto("/?app=photos&test", page=p)
            control(wait(lambda: "tab-Albums" in targets(p) or "Albums" in targets(p), 90), "Photos is open", sorted(targets(p))[:60])
            U.click_target(p, "Albums" if "Albums" in targets(p) else "tab-Albums")
            card = f"album-card:Trip {T}"
            control(wait(lambda: card in targets(p)), "the album is listed", [t for t in targets(p) if "album" in t])
            U.click_target(p, card)
            U.click_target(p, "pill-Share")
            control(wait(lambda: window(p).get("loaded")), "the Share window has its people", window(p))
            return p

        def role(p, name, row):
            U.click_target(p, f"Access for {name.capitalize()} {T}")
            full = wait(lambda: next((k for k in targets(p) if k.split("\n")[0] == row), None), 10)
            control(full, f"the menu has {row!r}", sorted(targets(p))[:80])
            U.click_target(p, full)

        def chosen(p): return dict(window(p).get("people") or [])
        link = "Anyone signed in with the link can view"
        before = kept()
        control(before == (True, {"ada": "manager", bob: "viewer", dan: "manager", eve: "viewer"}), "the album's link and people", before)
        p = share_window(ada)
        U.click_target(p, link)
        role(p, "bob", "Remove access")
        shot(p, "b-chosen")
        # What carries the link's change is refused (whichever address the page sends it to).
        refuse = lambda r: r.fulfill(status=500, content_type="application/json", body='{"error": "couldn\'t save the album"}') \
            if '"link"' in (r.request.post_data or "") else r.continue_()  # noqa: E731
        p.route("**" + at + "/*", refuse)
        U.click_target(p, "Save")
        p.wait_for_timeout(2500)
        shot(p, "b-refused")
        stays = check(window(p).get("open") and window(p).get("error"), "b the window stays and says why", window(p))
        check(kept() == before, "b nothing was changed", kept())
        p.unroute("**" + at + "/*")
        if stays:
            # The same with a real failure: the server can't write the album's list.
            blocked = Path(f"/srv/build/testdata/sstest{int(s.base.rstrip('/').rsplit(':', 1)[1]) - 3100}/data/.starsheets/albums-616461.json.tmp")
            control(blocked.parent.is_dir(), "the server's data is on this box", blocked)
            (blocked / "x").mkdir(parents=True)
            try:
                U.click_target(p, "Save")
                p.wait_for_timeout(2500)
                check(window(p).get("open") and window(p).get("error"), "b a disk that can't be written: it stays too", window(p))
                check(kept() == before, "b and nothing was changed", kept())
            finally:
                shutil.rmtree(blocked)
            check(chosen(p).get(bob) in (None, "", "remove"), "b Bob is still chosen to go", window(p))
            U.click_target(p, "Save")
            check(wait(lambda: not window(p).get("open")), "b Save again closes the window", window(p))
            check(kept() == (False, {"ada": "manager", dan: "manager", eve: "viewer"}), "b link and people are both kept", kept())
            shot(p, "b-saved")
        p.close()

        # c
        call(ada, "POST", at + "/members", {"members": [[bob, "viewer"], [dan, "manager"], [eve, "viewer"]]})
        p, q = share_window(ada), share_window(who["dan"])
        role(p, "bob", "Editor")
        role(q, "eve", "Remove access")
        for w, name in ((p, "Ada"), (q, "Dan")):
            U.click_target(w, "Save")
            control(wait(lambda w=w: not window(w).get("open")), f"{name}'s window is saved", window(w))
        check(kept()[1] == {"ada": "manager", bob: "editor", dan: "manager"}, "c both changes are kept", kept())
        p.close(), q.close()

        # d
        call(ada, "POST", at + "/members", {"members": [[bob, "editor"], [dan, "manager"], [cleo, "viewer"]]})
        call(ada, "POST", f"/api/files/{csv}/sharing", {"people": {cleo: "view"}})
        call(ada, "POST", at + "/settings", {"link": False})
        control(kept() == (False, {"ada": "manager", bob: "editor", dan: "manager", cleo: "viewer"}), "Cleo is in the album, its link is off", kept())
        q = opened(who["cleo"], csv)
        q.wait_for_timeout(1500)
        control("Close" not in targets(q), "Cleo's file is still open")
        call(ada, "DELETE", f"/api/users?username={cleo}")
        check(cut_off(q), "d the file the removed account has open is cut off")
        check(not may_open(who["cleo"], csv), "d and can't be asked for")
        check(cleo not in kept()[1], "d the album doesn't list the account", kept())
        shot(q, "d-removed")
        # A new account of that name starts with nothing.
        call(ada, "POST", "/api/users", {"username": cleo, "name": "Cleo again", "password": cleo + "-password"})
        again = person(cleo, cleo + "-password")
        check(not may_open(again, csv) and again.request.get(s.base + at).status == 404, "d a new account of that name has neither")
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


main()
