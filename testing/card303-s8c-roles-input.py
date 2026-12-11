#!/usr/bin/env python3
"""Card 303 step 8c browser check: a shared drive's role shows in Sheets and Docs ("View only: you are a Viewer in <drive>").
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card303-s8c-roles-input.py
Seed: ada makes a drive, bob is Viewer, eve is Editor; ada puts a sheet and a doc in it. Real clicks and typing (page.mouse /
page.keyboard); painted text is read from the app's test state (Sheets saveStatus, Docs viewReason); the server is asked
whether a typed word was saved. Also: ada's first GET sharing right after the files are made (regression watch, 404 = FAIL)."""
import json, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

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

def state(p, hook):
    p.wait_for_function(f"window.{hook}", timeout=180_000)
    return json.loads(p.evaluate(f"async () => await {hook}.wait({hook}.state())")).get("ok") or {}


def dstate(p, hook):
    st = state(p, hook)
    return st.get("shell") or st if hook == "stardocs" else st

def open_as(s, user, pw, path, hook):
    c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(False)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto(path, page=p); state(p, hook); return c, p

def saved_has(own, base, fid, word):
    # GET /api/files/{id} is the content the apps load (/raw is for photos/video only: 415 for xlsx/docx).
    r = own.request.get(base + f"/api/files/{fid}")
    if r.status != 200: raise SystemExit(f"FAIL: read error, GET file {r.status} (never counted as absent)")
    b = r.body()
    if word.encode() in b: return True
    try:  # xlsx/docx are zips: look in every part
        import io, zipfile
        z = zipfile.ZipFile(io.BytesIO(b))
        return any(word.encode() in z.read(n) for n in z.namelist())
    except Exception: return False

def main():
    b = __import__("os").environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        users = {}
        for tag in ("bobk", "evek"):
            u, pw = tag + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
            r = own.request.post(s.base + "/api/users", headers=J, data=json.dumps({"username": u, "name": tag, "password": pw}))
            check(r.status in (200, 201), f"seed: account {tag}", r.status); users[tag] = (u, pw)
        D = s.unique("c303s8c")
        r = own.request.post(s.base + "/api/drives", headers=J, data=json.dumps({"name": D}))
        d = r.json(); did = d.get("id"); check(r.status in (200, 201) and bool(did), "seed: drive made", r.status)
        r = own.request.put(s.base + f"/api/drives/{did}/members", headers=J, data=json.dumps(
            {"members": [["ada", "manager"], [users["bobk"][0], "viewer"], [users["evek"][0], "editor"]], "version": d.get("version")}))
        check(r.status == 200, "seed: bob Viewer, eve Editor", r.status)
        ids = {}
        for kind in ("sheet", "doc"):
            r = own.request.post(s.base + f"/api/new?kind={kind}&name={s.unique('c303s8c-' + kind)}&folder={quote('+' + did)}&token=s8c{secrets.token_hex(4)}")
            check(r.status in (200, 201), f"seed: {kind} made inside the drive", r.status); ids[kind] = (r.json() or {}).get("id")
            g = own.request.get(s.base + f"/api/files/{ids[kind]}/sharing")  # regression watch: right after creation
            check(g.status == 200, f"manager's first GET sharing on the new {kind} answers 200", (g.status, g.text()[:60]))
        paths = {"sheet": ("/?file=%s&test", "starsheets"), "doc": ("/docs/?file=%s&test", "stardocs")}
        took = {}; words = {}
        for kind in ("sheet", "doc"):
            for who, role in (("evek", "Editor"), ("bobk", "Viewer")):
                u, pw = users[who]
                path, hook = paths[kind]; fid = ids[kind]; word = f"w{secrets.token_hex(4)}"; words[(kind, role)] = word
                c, p = open_as(s, u, pw, path % fid, hook); time.sleep(4)
                st = state(p, hook)
                if kind == "sheet":
                    line = wait(lambda: (lambda t: t if t and t != "Saved" else None)(state(p, hook).get("saveStatus")), 20) or state(p, hook).get("saveStatus")
                    if role == "Viewer": check(line == f"View only: you are a Viewer in {D}", f"viewer sheet says the drive's role", line)
                    else: check(not str(line).startswith("View only"), "editor sheet is not View only", line)
                    p.mouse.click(300, 300); time.sleep(0.5)
                else:
                    if role == "Viewer":
                        why = wait(lambda: dstate(p, hook).get("viewReason"), 20)
                        check(dstate(p, hook).get("viewOnly") is True and why == f"You are a Viewer in {D}", "viewer doc is view only and says why", (dstate(p, hook).get("viewOnly"), why))
                    else:
                        check(dstate(p, hook).get("viewOnly") is False and not dstate(p, hook).get("viewReason"), "editor doc is editable, no reason", (dstate(p, hook).get("viewOnly"), dstate(p, hook).get("viewReason")))
                    p.mouse.click(650, 400); time.sleep(0.5)
                p.keyboard.type(word, delay=40); p.keyboard.press("Enter"); time.sleep(0.5)
                p.screenshot(path=f"{s.shots}/c303s8c-{b}-{who}-{kind}.png"); print("shot", f"{s.shots}/c303s8c-{b}-{who}-{kind}.png", flush=True)
                if role == "Viewer":
                    # the Editor's word was proven saved through saved_has first; now wait longer than that save took
                    time.sleep(max(10, 2 * took[kind] + 5))
                    check(not saved_has(own, s.base, fid, word), f"viewer typing in the {kind} is not saved on the server (waited {max(10, 2 * took[kind] + 5):.0f}s)", word)
                    check(saved_has(own, s.base, fid, words[(kind, "Editor")]), f"same read still sees the editor's word in the {kind}", words[(kind, "Editor")])
                else:
                    t0 = time.time()
                    ok = bool(wait(lambda: saved_has(own, s.base, fid, word), 30)); took[kind] = time.time() - t0
                    check(ok, f"editor typing in the {kind} is saved on the server ({took[kind]:.1f}s)", word)
                c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
