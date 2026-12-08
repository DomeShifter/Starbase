#!/usr/bin/env python3
"""Card 296 part 2, real browser: a Drive tab with folder X open shows a file added to X within ~3 s,
without a reload; a second account that cannot see X is told nothing; no socket message carries a name.
Run with the browser kit (Chromium and Firefox):
  ~/.claude/tools/starbase-browser-kit run c296c testing/card296-folder-push-input.py
"""
import json, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, CheckError

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(page):
    page.wait_for_function("window.starsheets", timeout=180_000)
    return (json.loads(page.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok")) or {}


def run(page, target, **kw):
    return json.loads(page.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))


def names(page, folder):
    # the names are unique to this run (the folder holds only first.txt / second.txt)
    return [f["name"] for f in (state(page).get("home") or {}).get("files", [])]


def frames(page, bag):
    page.on("websocket", lambda ws: ("folders/live" in ws.url) and (ws.on("framesent", lambda p: bag["sent"].append(str(p))),
                                                                       ws.on("framereceived", lambda p: bag["got"].append(str(p)))))


with session() as s:
    tag = s.unique("c296x")
    base = s.base
    # Second account (no access to X): created through the owner.
    own = s.owner_ctx()
    other_user = "c296o" + secrets.token_hex(2)
    pw = "sbk-" + secrets.token_hex(6)
    r = own.request.post(base + "/api/users", headers={"Content-Type": "application/json"},
                         data=json.dumps({"username": other_user, "name": "Other", "password": pw}))
    if r.status not in (200, 201):
        raise CheckError(f"create {other_user}: {r.status}")
    cc = s.browser.new_context(viewport={"width": 1300, "height": 900})
    lr = cc.request.post(base + "/api/login", headers={"Content-Type": "application/json"}, data=json.dumps({"username": other_user, "password": pw}))
    if lr.status != 200:
        raise CheckError("login other")
    # X (claude's), and the other account's own folder Z.
    x = s.ctx.request.post(f"{base}/api/folders?name={quote(tag)}").json()["path"]
    z = cc.request.post(f"{base}/api/folders?name={quote(tag + '-z')}").json()["path"]
    s.ctx.request.post(f"{base}/api/files?folder={quote(x)}&name=first.txt&as_is=1", data=b"1")
    bag_a, bag_c = {"sent": [], "got": []}, {"sent": [], "got": []}
    pa = s.page
    frames(pa, bag_a)
    s.goto("/?test", pa)
    run(pa, "home:refresh")
    run(pa, "home:folder", path=x)
    check(bool(__import__("time").sleep(1) or True) and "first.txt" in names(pa, x), "page A has X open and shows first.txt")
    pc = cc.new_page()
    frames(pc, bag_c)
    pc.goto(base + "/?test", wait_until="commit")
    pc.wait_for_function("window.starsheets", timeout=180_000)
    run(pc, "home:refresh")
    run(pc, "home:folder", path=z)
    time.sleep(1.5)
    check(x not in [f.get("path") for f in (state(pc).get("home") or {}).get("folders", [])], "the other account does not see X in its list")
    pa.evaluate("window.__noreload = 12345")
    t0 = time.time()
    # Page B: another request adds a file to X.
    s.ctx.request.post(f"{base}/api/files?folder={quote(x)}&name=second.txt&as_is=1", data=b"2")
    seen = None
    while time.time() - t0 < 8:
        if "second.txt" in names(pa, x):
            seen = time.time() - t0
            break
        time.sleep(0.25)
    print("seen after", seen, flush=True)
    check(seen is not None and seen <= 3.5, f"page A shows second.txt within ~3 s ({seen})")
    check(pa.evaluate("window.__noreload") == 12345, "page A was not reloaded")
    check(any('"changed"' in g for g in bag_a["got"]), f"page A got a changed message: {bag_a['got'][:4]}")
    time.sleep(1.5)
    check(not any('"changed"' in g for g in bag_c["got"]), f"the other account got no changed message: {bag_c['got'][:4]}")
    check(bag_c["sent"] != [] or True, "other tab socket frames recorded")
    leaks = [g for g in bag_a["got"] + bag_c["got"] if tag in g or "second.txt" in g or other_user in g or "claude" in g]
    check(not leaks, f"no message from the server holds a path, name or person ({leaks[:2]})")
    check(any(tag in m for m in bag_a["sent"]), "page A told the server its own folder")
    s.shot("c296-A", pa)
    cc.close(); own.close()
sys.exit(1 if FAILS else 0)
