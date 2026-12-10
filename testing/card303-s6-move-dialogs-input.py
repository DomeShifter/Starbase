#!/usr/bin/env python3
"""Card 303 step 6 browser check: the warnings when moving files into or out of a shared drive.
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s6-move-dialogs-input.py
Seed through the server: ada (Manager) makes a drive with eve as Editor; bob is no member. A file shared with bob plus a public
link, a file with no shares, and a folder with two shared files inside sit in ada's own folder.
Real clicks: select the item, Move to..., pick the drive, Move here; read the question; Cancel (server unchanged) or Move
(server: in the drive, share and link gone). Editor: Move out greyed with its reason. Manager: moving out warns with the member
count and the file lands in My files. Exit 1 on any FAIL."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok

def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return (json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {})
def home(p): return state(p).get("home") or {}
def targets(p): return state(p).get("targets") or {}
def mv_in(p): return (home(p).get("shared_drives") or {}).get("move_in") or {}

def wait(fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def click(p, name, secs=30, button="left"):
    tg = wait(lambda: targets(p).get(name), secs)
    if not check(bool(tg), f"target {name} exists", sorted(targets(p))[:25]): return False
    p.mouse.move(*tg[:2]); time.sleep(0.3); p.mouse.click(*tg[:2], button=button); time.sleep(0.8); return True

def open_as(s, user, pw, path, w=1300, h=900):
    c = s.browser.new_context(color_scheme="light", viewport={"width": w, "height": h})
    c.add_init_script(_store_js(False)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto(path, page=p); return c, p

def snap(s, p, name):
    f = os.path.join(s.shots, f"{name}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        def api(m, path, data=None, ctx=None):
            kw = {"headers": J, "data": json.dumps(data)} if isinstance(data, dict) else ({"data": data} if data is not None else {})
            return getattr(ctx or own, "request").__getattribute__(m)(s.base + path, **kw)
        bob, bpw = "bobk" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        eve, epw = "evek" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        for u, pw in ((bob, bpw), (eve, epw)):
            r = api("post", "/api/users", {"username": u, "name": u[:4].title() + " " + u[-3:], "password": pw}); check(r.status in (200, 201), f"seed: account {u}", r.status)
        D = s.unique("c303s6-drive")
        d = api("post", "/api/drives", {"name": D}).json(); did = d["id"]
        r = api("put", f"/api/drives/{did}/members", {"members": [["ada", "manager"], [eve, "editor"]], "version": d.get("version")})
        check(r.status == 200, "seed: eve is Editor of the drive", r.status)
        ROOT = api("post", f"/api/folders?name={quote(s.unique('c303s6'))}").json()["path"]
        def upload(folder, name):
            r = api("post", f"/api/files?folder={quote(folder)}&name={name}&as_is=1", b"data " + name.encode()); assert r.status in (200, 201), r.status
            return r.json()["id"]
        def share(fid, with_bob=True, link=False):
            body = {}
            if with_bob: body["people"] = {bob: "view"}
            if link: body["public"] = {"on": True}
            r = api("post", f"/api/files/{fid}/sharing", body); assert r.status == 200, r.text()
            return (r.json().get("public") or {}).get("token")
        def where(fid):
            for f in (api("get", "/api/files").json().get("files") or []) + (api("get", f"/api/files?folder=%2B{did}").json().get("files") or []):
                if f["id"] == fid: return f["folder"]
            return None
        shared = upload(ROOT, "quote-shared.txt"); token = share(shared, True, True)
        check(bool(token) and api("get", f"/api/public/{token}", ctx=None).status == 200, "seed: link opens before the move", token)
        plain = upload(ROOT, "plain-note.txt")
        PACK = api("post", f"/api/folders?path={quote(ROOT)}&name=Pack").json()["path"]
        for n in ("in-one.txt", "in-two.txt"): share(upload(PACK, n), True, False)
        upload(PACK, "in-three.txt")
        indrive = upload("+" + did, "team-file.txt")
        indrive2 = upload("+" + did, "team-two.txt")
        page = f"/?test&dir={quote(ROOT)}"
        def select(p, label):
            wait(lambda: targets(p).get(f"item:{label}"), 40); return click(p, f"item:{label}")
        def pick_drive(p):
            if not click(p, "drive:head:sel:move"): return False
            wait(lambda: not (home(p).get("move_to") or {}).get("loading"), 20)
            # Many places on this server: the drive's row can sit below the fold, so find it with the search box.
            if not click(p, "drive:move:search"): return False
            p.keyboard.type(D[:20]); time.sleep(0.8)
            if not click(p, f"drive:move:row:{D}"): return False
            wait(lambda: not (home(p).get("move_to") or {}).get("loading"), 20)
            return click(p, "drive:move:main")
        def into_drive(p):
            # The way a person does: open Shared drives in the side menu, click the drive.
            if "h:drives" not in ((home(p).get("tree") or {}).get("expanded") or []):
                wait(lambda: "Shared drives" in (home(p).get("tree") or {}).get("labels", []), 40); click(p, "drive:tree:toggle:h:drives")
            click(p, f"drive:tree:row:d:+{did}"); time.sleep(1.0)
        def ask(p):
            return wait(lambda: mv_in(p).get("asked"), 30) or {}

        # Manager moving a shared file (Bob + link) into the drive
        c, p = open_as(s, "ada", "adapassword", page)
        select(p, "quote-shared.txt"); pick_drive(p)
        a = ask(p); loses = a.get("loses") or ""
        check("Bob" in loses and "link" in loses and "lose access" in loses, "warning names Bob and the link", a)
        check(f"into {D}" in (a.get("title") or ""), "warning title names the drive", a.get("title"))
        snap(s, p, f"c303s6-{b}-warning-shared")
        click(p, "drive:movein:cancel"); time.sleep(1.0)
        check(mv_in(p).get("waiting") is False and where(shared) == ROOT, "Cancel leaves it in place (server: still in the folder)", where(shared))
        check(api("get", f"/api/public/{token}").status == 200, "Cancel: link still opens")
        select(p, "quote-shared.txt"); pick_drive(p); ask(p)
        click(p, "drive:movein:move"); time.sleep(2.0)
        check(wait(lambda: where(shared) == "+" + did, 20), "Move puts it in the drive (server)", where(shared))
        check(api("get", f"/api/public/{token}").status != 200, "the public link is gone (server)")
        r = api("get", f"/api/files/{shared}", ctx=None)
        bc = s.browser.new_context(); _login(bc, s.base, bob, bpw)
        check(bc.request.get(s.base + f"/api/files/{shared}").status in (403, 404), "Bob can no longer open it (server)")
        bc.close()
        # No shares: simple confirm
        select(p, "plain-note.txt"); pick_drive(p); a = ask(p)
        check(bool(a) and a.get("loses") is None and "members of" in (a.get("gains") or ""), "unshared file gives the simple confirm (no loss box)", a)
        snap(s, p, f"c303s6-{b}-simple")
        click(p, "drive:movein:cancel"); time.sleep(0.8)
        # Folder with shared files inside
        select(p, "Pack"); pick_drive(p); a = ask(p)
        check("Bob" in (a.get("loses") or "") and "2 files inside are shared with 1 person" in (a.get("loses_line") or ""), "folder: warning names Bob and counts the 2 shared files inside (not the unshared third)", a)
        snap(s, p, f"c303s6-{b}-warning-folder")
        click(p, "drive:movein:cancel"); time.sleep(0.8)
        c.close()
        # Editor: Move out greyed with its reason
        c, p = open_as(s, eve, epw, "/?test", h=1150); into_drive(p)
        if not check(bool(wait(lambda: targets(p).get("item:team-file.txt"), 40)), "Editor: the drive's file is listed", sorted(targets(p))[:25]): snap(s, p, f"c303s6-{b}-editor-blind")
        p.mouse.click(*targets(p)["item:team-file.txt"][:2], button="right"); time.sleep(1.0)
        tg = targets(p)
        check("Move out of the drive" in tg, "Editor: right-click shows Move out of the drive", sorted(tg)[:20])
        mo = (home(p).get("menu") or [])
        # The menu scrolls inside itself: wheel it down so the greyed row and its reason are in the shot.
        p.mouse.move(780, 600)
        p.mouse.wheel(0, 400); time.sleep(0.8)
        snap(s, p, f"c303s6-{b}-editor-greyed")
        c.close()
        # Manager moving out
        c, p = open_as(s, "ada", "adapassword", "/?test"); into_drive(p)
        select(p, "team-file.txt")
        if click(p, "drive:head:sel:move"):
            wait(lambda: not (home(p).get("move_to") or {}).get("loading"), 20)
            click(p, "drive:move:back")
            wait(lambda: not (home(p).get("move_to") or {}).get("loading"), 20)
            # Back from the drive's top lands on My files, the place a Manager may move out to.
            mt = home(p).get("move_to") or {}
            check(mt.get("place_label") == "My files" and mt.get("main_on") is True, "Manager: Move to... offers My files as the place to move out to", mt.get("places"))
            click(p, "drive:move:main")
            a = ask(p)
            if not a: print("DEBUG out", json.dumps({k: home(p).get(k) for k in ("error", "move_to", "move_ask")})[:500], json.dumps(mv_in(p)), flush=True); snap(s, p, f"c303s6-{b}-out-blind")
            check("The 2 members of" in (a.get("loses") or "") and "lose access" in (a.get("loses") or "") and "out of" in (a.get("title") or ""), "Manager: moving out warns with the member count", a)
            snap(s, p, f"c303s6-{b}-warning-out")
            click(p, "drive:movein:move"); time.sleep(2.0)
            f = wait(lambda: where(indrive) not in (None, "+" + did) and where(indrive), 20)
            check(bool(f) and "/" not in str(f) and not str(f).startswith("+"), "after Move the file is in My files (server)", f)
        c.close()
        # Mixed selection (a drive file plus a My files file): refused with the message, nothing moves (server)
        c, p = open_as(s, "ada", "adapassword", page)
        sr = wait(lambda: targets(p).get("drive:search"), 20)
        if check(bool(sr), "mixed: the search box is on screen", sr):
            click(p, "drive:search"); p.keyboard.type("te"); time.sleep(1.5)
            # Ctrl+A in the search box selects the typed text, not files: click one result, Ctrl-click the other.
            ok2 = wait(lambda: targets(p).get("item:team-two.txt") and targets(p).get("item:quote-shared.txt"), 20)
            check(bool(ok2), "mixed: both files are in the search results", sorted(k for k in targets(p) if k.startswith("item:")))
            click(p, "item:team-two.txt"); t2 = targets(p).get("item:quote-shared.txt")
            if t2: p.keyboard.down("Control"); p.mouse.click(*t2[:2]); p.keyboard.up("Control"); time.sleep(0.8)
            print("INFO mixed: selected", home(p).get("selected"), flush=True)
            before = (where(indrive2), where(shared))
            if click(p, "drive:head:sel:move", secs=8) or click(p, "bar:sel:move", secs=8):
                time.sleep(1.0); snap(s, p, f"c303s6-{b}-mixed-after-move")
                print("DIAG mixed after Move:", {k: v for k, v in home(p).items() if k in ("error", "selected", "dialog", "move", "picker", "search", "path", "folder")}, flush=True)
                check("separately from your other files" in str(home(p).get("error") or ""), "mixed selection is refused with the message", home(p).get("error"))
                check((where(indrive2), where(shared)) == before, "mixed refused: nothing moved (server)", (before, where(indrive2), where(shared)))
            else:
                check(False, "mixed: the selection bar's Move to... is reachable", sorted(targets(p))[:30])
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
