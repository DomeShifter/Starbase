#!/usr/bin/env python3
"""Card 303 step 7b-A browser check: drive files in Search, Recent and Starred, and the "added you" notice.
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s7b-rows-input.py
Seed (API): ada (Manager) makes the drive "Family" with bob as Viewer and puts a uniquely named file in it; carol is no member yet.
Real input: bob types in the search box, right-clicks the result (Share absent, "Show in Family" present, which opens the folder),
stars it (Starred lists it), opens it (Recent lists it); ada adds carol; carol sees the toast, clicks Open (lands in the drive;
server: her notice is gone). Exit 1 on any FAIL, 3 when the script could not do a step."""
import json, os, secrets, sys, time
from starbase_browser import session, _store_js, _login, J
from starbase_ui import drive_search, context_menu, click_target, wait_target, home, targets

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok

def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def open_as(s, user, pw, path="/?test"):
    c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(False)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto(path, page=p); return c, p

def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def line_of(p, fid):
    return next((f.get("line") for f in (home(p).get("files") or []) if f.get("id") == fid), None)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        def api(m, path, data=None, ctx=None):
            kw = {"headers": J, "data": json.dumps(data)} if isinstance(data, dict) else ({"data": data} if data is not None else {})
            return getattr(ctx or own, "request").__getattribute__(m)(s.base + path, **kw)
        users = {}
        for tag in ("bobk", "carolk"):
            u, pw = tag + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
            r = api("post", "/api/users", {"username": u, "name": tag, "password": pw}); check(r.status in (200, 201), f"seed: account {tag}", r.status); users[tag] = (u, pw)
        bob, carol = users["bobk"][0], users["carolk"][0]
        d = api("post", "/api/drives", {"name": "Family"}).json(); did = d["id"]
        r = api("put", f"/api/drives/{did}/members", {"members": [["ada", "manager"], [bob, "viewer"]], "version": d.get("version")})
        check(r.status == 200, "seed: bob is a member of Family", r.status)
        word = "zq" + secrets.token_hex(3)
        name = f"{word}-budget.txt"
        r = api("post", f"/api/files?folder=%2B{did}&name={name}&as_is=1", b"data " + name.encode()); assert r.status in (200, 201), r.status
        fid = r.json()["id"]

        # bob: search, menu, star, open
        c, p = open_as(s, *users["bobk"])
        items = drive_search(p, word)
        check(f"item:{name}" in items, "bob: search finds the drive file", items)
        check(wait(lambda: line_of(p, fid)) == "in Family", "bob: the row says 'in Family'", line_of(p, fid))
        snap(s, p, f"c303s7b-{b}-search")
        click_target(p, f"item:{name}", button=3, settle=1.0)
        labels = wait(lambda: [m.get("label") for m in (home(p).get("menu") or [])]) or []
        check("Show in Family" in labels and "Share…" not in labels, "bob: menu has Show in Family and no Share", labels)
        snap(s, p, f"c303s7b-{b}-menu")
        p.keyboard.press("Escape"); time.sleep(0.5)
        context_menu(p, name, "Show in Family"); time.sleep(1.5)
        v = home(p).get("view")
        check(isinstance(v, dict) and v.get("drive") == did and not str(v.get("path")).count("/"), "Show in Family opens the drive folder", v)
        check(bool(wait(lambda: targets(p).get(f"item:{name}"))), "the file is listed in the folder", sorted(targets(p))[:10])
        drive_search(p, word)
        context_menu(p, name, "Star"); time.sleep(1.0)
        click_target(p, "drive:menu:view:starred")
        check(bool(wait_target(p, f"item:{name}")), "Starred lists the drive file")
        check(wait(lambda: line_of(p, fid)) == "in Family", "Starred row says 'in Family'", line_of(p, fid))
        snap(s, p, f"c303s7b-{b}-starred")
        context_menu(p, name, "Open"); time.sleep(2.0)
        s.goto("/?test", page=p)
        click_target(p, "drive:menu:view:recent")
        check(bool(wait_target(p, f"item:{name}")), "Recent lists the opened drive file")
        check(wait(lambda: line_of(p, fid)) == "in Family", "Recent row says 'in Family'", line_of(p, fid))
        c.close()

        # ada adds carol; carol sees the notice
        d = api("get", f"/api/drives/{did}").json()
        r = api("put", f"/api/drives/{did}/members", {"members": [["ada", "manager"], [bob, "viewer"], [carol, "editor"]], "version": d.get("version")})
        check(r.status == 200, "ada adds carol", r.status)
        c, p = open_as(s, *users["carolk"])
        check(bool(wait_target(p, "message-bar:action")), "carol sees the notice toast with Open")
        snap(s, p, f"c303s7b-{b}-notice")
        check(bool(targets(p).get("message-bar:second")), "the toast has the second button")
        click_target(p, "message-bar:action"); time.sleep(1.5)
        v = home(p).get("view")
        check(isinstance(v, dict) and v.get("drive") == did, "Open goes to the drive", v)
        n = c.request.get(s.base + "/api/drives").json().get("notices")
        check(n == [], "server: carol's notice is gone", n)
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
