#!/usr/bin/env python3
"""Card 316 step 1 browser check: the side menu groups shared folders under a "Shared with me" heading.
Run (per browser): SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card316-s1-sidemenu-input.py
Seed: ada makes a folder (with a picture) and shares it with a fresh user as Can view. That user, in Drive (light)
and Photos (dark): My files, then the heading Shared with me, the folder under it ("Ada · Can view"), not under My files;
real click on it in Photos opens it. ada: Everyone's files collapsed, her own space not repeated. Exit 1 on any FAIL."""
import json, os, secrets, sys, time
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, APP_READY, J

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok: FAILS.append(what)
    return ok

def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return (json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {})

def run(p, target, **kw):
    return json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))"))

def wait(fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.5)
    return None

def png(s):
    from base64 import b64decode  # 1x1 PNG is enough for "a picture"; unique bytes per run
    return b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")

def open_as(s, user, pw, dark, path="/?test"):
    c = s.browser.new_context(color_scheme="dark" if dark else "light", viewport={"width": 1300, "height": 900})
    c.add_init_script(_store_js(dark)); _login(c, s.base, user, pw)
    p = c.new_page(); s.goto(path, page=p); return c, p

def tree(p, photos=False):  # Drive: home.tree; Photos keeps its own menu at home.photos.tree.tree
    h = state(p).get("home") or {}
    return ((((h.get("photos") or {}).get("tree") or {}).get("tree")) if photos else h.get("tree")) or {}

def snap(s, p, name, theme):  # s.shot() always suffixes the session's scheme; name by the page's real theme
    f = os.path.join(s.shots, f"{name}-{theme}.png"); p.screenshot(path=f); print("shot", f, flush=True)

def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        own = s.owner_ctx()
        bob, bpw = "bobk" + secrets.token_hex(3), "sbk-" + secrets.token_hex(6)
        r = own.request.post(s.base + "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bob", "password": bpw}))
        check(r.status in (200, 201), "seed: recipient account", r.status)
        F = s.unique("c316-share")
        r = own.request.post(s.base + f"/api/folders?path=ada&name={quote(F)}"); fp = r.json()["path"]
        r = own.request.post(s.base + f"/api/files?folder={quote(fp)}&name=pic.png&as_is=1", data=png(s))
        check(r.status in (200, 201), "seed: picture in the folder", r.status)
        r = own.request.post(s.base + f"/api/folders/sharing?path={quote(fp)}", headers=J, data=json.dumps({"people": {bob: "view"}}))
        check(r.status == 200, "seed: shared as Can view", r.status)
        print("shared folder", fp, flush=True)

        def menu_checks(p, app, tag):
            ph = app == "photos"
            t = wait(lambda: (lambda t: t if any(F in x for x in t.get("rows", [])) else None)(tree(p, ph)), 40) or tree(p, ph)
            rows, labels, notes = t.get("rows", []), t.get("labels", []), t.get("notes", [])
            print(app, "rows", rows, "labels", labels, "notes", notes, "expanded", t.get("expanded"), flush=True)
            i = next((k for k, x in enumerate(rows) if F in x), -1)
            h = rows.index("h:shared") if "h:shared" in rows else -1
            check(bool(labels) and labels[0] == "My files", f"{tag}: first row is My files", labels[:2])
            check(h > 0 and labels[h] == "Shared with me", f"{tag}: Shared with me heading present", labels[h] if h >= 0 else None)
            check(i > h > 0, f"{tag}: shared folder is listed after the heading, not at My files", (h, i))
            check(i >= 0 and "Ada" in notes[i] and "Can view" in notes[i], f"{tag}: row says owner and Can view (Ada · Can view)", notes[i] if i >= 0 else None)
            return rows[i] if i >= 0 else None

        # bob, Drive, light
        c, p = open_as(s, bob, bpw, False); p.set_viewport_size({"width": 1300, "height": 900})
        rid = menu_checks(p, "drive", "bob Drive light"); time.sleep(1.5); snap(s, p, f"c316-{b}-bob-drive", "light"); c.close()
        # bob, Photos, dark
        c, p = open_as(s, bob, bpw, True)
        run(p, "home:photos", on=True); time.sleep(2)
        rid = menu_checks(p, "photos", "bob Photos dark"); time.sleep(1.5); snap(s, p, f"c316-{b}-bob-photos", "dark")
        if rid:
            tg = state(p).get("targets") or {}
            tgt = f"photos:tree:row:{rid}"
            if check(tgt in tg, "photos: shared folder row has a click target", tgt):
                p.mouse.move(*tg[tgt][:2]); time.sleep(0.3); p.mouse.click(*tg[tgt][:2])
                def got():
                    st = state(p); ph = (st.get("home") or {}).get("photos") or {}
                    return tree(p, True).get("selected") == rid and ph
                ph = wait(got, 30) or {}
                st = state(p); ph = (st.get("home") or {}).get("photos") or {}
                print("photos after click: selected", tree(p, True).get("selected"), "head", (ph.get("head") or {}).get("title"),
                      {k: ph.get(k) for k in ("folder", "count", "items", "error")}, flush=True)
                check(tree(p, True).get("selected") == rid, "photos: click selects the shared folder (no fall back to My files)", tree(p, True).get("selected"))
                check(F in str((ph.get("head") or {}).get("title") or ph.get("folder") or ""), "photos: opened folder is the shared one", (ph.get("head") or {}).get("title"))
                time.sleep(2); snap(s, p, f"c316-{b}-bob-photos-open", "dark")
        c.close()
        # ada, Drive dark
        c, p = open_as(s, "ada", "adapassword", True)
        t = (wait(lambda: tree(p).get("rows"), 40) and tree(p)) or {}
        print("ada rows", t.get("rows"), "labels", t.get("labels"), "expanded", t.get("expanded"), flush=True)
        rows = t.get("rows", [])
        check("e:" in rows, "ada: Everyone's files row present", rows)
        check("e:" not in (t.get("expanded") or []), "ada: Everyone's files is collapsed", t.get("expanded"))
        check("e:ada" not in rows and "e:me" not in rows and rows.count("m:") <= 1, "ada: own space not repeated", rows)
        check(sum(1 for x in t.get("labels", []) if x == "My files") == 1, "ada: one My files", t.get("labels"))
        time.sleep(1.5); snap(s, p, f"c316-{b}-ada-drive", "dark"); c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

main()
