#!/usr/bin/env python3
"""Card 303 slice 7b-B part B2 browser check: the drive Activity window (More > Activity).
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s7bB-b2-input.py
Seed (real server actions only): ada makes drive Family, adds bob (Viewer), moves her file into it; later 55 role changes.
carol has an account but is not a member. Shared steps from starbase_ui (house::target names only). Exit 1 on any FAIL."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J
from starbase_ui import click_target, wait_target, targets, home

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok: FAILS.append(what)
    return ok

def wait(fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def act(p): return (home(p).get("shared_drives") or {}).get("activity") or {}
def tree(p): return home(p).get("tree") or {}

def open_as(s, user, pw):
    c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(False)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto("/?test", page=p); return c, p

def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def open_activity(p, did):
    wait(lambda: "Shared drives" in tree(p).get("labels", []), 40)
    if "h:drives" not in (tree(p).get("expanded") or []): click_target(p, "drive:tree:toggle:h:drives")
    click_target(p, f"drive:tree:row:d:+{did}")
    click_target(p, "drive:bar:more"); click_target(p, "Activity")
    return wait(lambda: act(p).get("loaded") and act(p).get("rows"), 30)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        def api(m, path, data=None, ctx=None, raw=None):
            kw = {"headers": J, "data": json.dumps(data)} if isinstance(data, dict) else ({"data": raw} if raw is not None else {})
            return getattr(ctx or own, "request").__getattribute__(m)(s.base + path, **kw)
        users = {}
        for tag in ("bob", "carol"):
            u, pw = tag + "k" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
            r = api("post", "/api/users", {"username": u, "name": tag.title() + " Test", "password": pw}); check(r.status in (200, 201), f"seed: account {tag}", r.status)
            users[tag] = (u, pw)
        bob, carol = users["bob"][0], users["carol"][0]
        D = s.unique("Family")
        d = api("post", "/api/drives", {"name": D}).json(); did = d.get("id")
        check(bool(did), "seed: ada makes the drive", d)
        def version(): return api("get", f"/api/drives/{did}").json().get("version")
        def members(bob_role):
            return api("put", f"/api/drives/{did}/members", {"members": [["ada", "manager"], [bob, bob_role]], "version": version()})
        check(members("viewer").status == 200, "seed: ada adds bob as a Viewer", None)
        MV = s.unique("c303b2") + ".txt"
        r = api("post", f"/api/files?folder=&name={quote(MV)}&as_is=1", raw=b"mine"); check(r.status in (200, 201), "seed: ada's own file", r.status)
        fid = r.json()["id"]
        r = api("post", "/api/files/batch", {"op": "move", "items": [{"id": fid, "folder": "+" + did}]}); check(r.status in (200, 202), "seed: ada moves it into the drive", r.status)
        job = r.json().get("job")
        st = wait(lambda: (lambda j: j if j.get("state") not in (None, "running") else None)(api("get", f"/api/files/batch/{job}").json()), 40) or {}
        check(st.get("state") == "done", "seed: the move finished", st)

        # 1. Bob (Viewer): More > Activity shows ada's 'added' and her move; no Show older (few lines)
        c, p = open_as(s, bob, users["bob"][1])
        got = open_activity(p, did)
        rows = act(p).get("rows") or []
        snap(s, p, f"c303b2-{b}-activity-bob")
        check(any("added you to" in r for r in rows), "bob sees the 'added you' line", rows)
        check(any("moved" in r and MV in r and "into" in r for r in rows), "bob sees ada's move of her file into the drive", rows)
        check(act(p).get("more") is False and "drive:activity:older" not in targets(p), "no Show older with a few lines", (act(p).get("more"), len(rows)))
        click_target(p, "Close")
        c.close()

        # 2. More than 50 lines: 55 real role changes by ada, then Show older appears and loads the rest
        for i in range(55):
            r = members("editor" if i % 2 == 0 else "viewer")
            if r.status != 200: check(False, f"seed: role change {i}", r.status); break
        c, p = open_as(s, bob, users["bob"][1])
        open_activity(p, did)
        rows = act(p).get("rows") or []
        snap(s, p, f"c303b2-{b}-activity-many")
        check(len(rows) == 50 and act(p).get("more") is True, "55+ lines: 50 rows and more=true", (len(rows), act(p).get("more")))
        check(bool(wait(lambda: targets(p).get("drive:activity:older"), 10)), "Show older is offered", None)
        for _try in range(3):
            # The button sits at the end of the window's own scroll list (below the visible part): wheel that list first.
            p.mouse.move(650, 400)
            for _ in range(6): p.mouse.wheel(0, 600); time.sleep(0.3)
            click_target(p, "drive:activity:older")
            more = wait(lambda: len(act(p).get("rows") or []) > 50 and act(p).get("more") is False, 8)
            print("INFO older try", _try, "target", targets(p).get("drive:activity:older"), "state", {k: v for k, v in act(p).items() if k != "rows"}, "rows", len(act(p).get("rows") or []), flush=True)
            if more: break
        snap(s, p, f"c303b2-{b}-activity-older")
        rows = act(p).get("rows") or []
        check(bool(more), "Show older loads the rest (more rows, no more button)", len(rows))
        check("drive:activity:older" not in targets(p), "Show older is gone at the end", None)
        c.close()

        # 3. Carol (not a member): Family not listed, activity 404
        c, p = open_as(s, carol, users["carol"][1])
        wait(lambda: "Shared drives" in tree(p).get("labels", []) or (home(p).get("shared_drives") or {}).get("drives") is not None, 30)
        time.sleep(2)
        names = [x.get("name") for x in (home(p).get("shared_drives") or {}).get("drives") or []]
        check(D not in names and D not in tree(p).get("labels", []), "carol: the drive is not listed", (names, tree(p).get("labels")))
        r = c.request.get(s.base + f"/api/drives/{did}/activity")
        check(r.status == 404, "carol: GET api/drives/<id>/activity is 404", r.status)
        snap(s, p, f"c303b2-{b}-carol")
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
