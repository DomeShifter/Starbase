#!/usr/bin/env python3
"""Card 316 step 4 browser check: the Photos "Shared with me" heading opens a page.
Run: SBK_BROWSER=chromium|firefox SLOT=<slot> ~/.claude/tools/starbase-browser-kit run JOB testing/card316-s4-photos-shared-page-input.py
Seed: ada makes a folder with a picture and shares it with a fresh user (Can view). That user, in Photos (dark): a real click on
the heading opens the page (title, FOLDERS lists the folder); a real click on the folder row opens it in the Library; typing and
wheel-scrolling on the page keep working. Exit 1 on any FAIL."""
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
        F = s.unique("c316s4-share")
        r = own.request.post(s.base + f"/api/folders?path=ada&name={quote(F)}"); fp = r.json()["path"]
        r = own.request.post(s.base + f"/api/files?folder={quote(fp)}&name=pic.png&as_is=1", data=png(s))
        check(r.status in (200, 201), "seed: picture in the folder", r.status)
        r = own.request.post(s.base + f"/api/folders/sharing?path={quote(fp)}", headers=J, data=json.dumps({"people": {bob: "view"}}))
        check(r.status == 200, "seed: shared as Can view", r.status)

        c, p = open_as(s, bob, bpw, True)
        run(p, "home:photos", on=True)
        tg = wait(lambda: (lambda t: t if "photos:tree:row:h:shared" in t else None)((state(p).get("targets") or {})), 40) or {}
        if check("photos:tree:row:h:shared" in tg, "heading row has a click target"):
            x, y = tg["photos:tree:row:h:shared"][:2]
            p.mouse.move(x, y); time.sleep(0.3); p.mouse.click(x, y)
            def page():
                ph = (state(p).get("home") or {}).get("photos") or {}
                return ph if ph.get("pageTitle") == "Shared with me" and (ph.get("shared") or {}).get("state") == "ready" else None
            ph = wait(page, 40) or {}
            check(bool(ph), "heading click opens the page and it is ready", (ph.get("shared") or {}))
            check(F in ((ph.get("shared") or {}).get("folders") or []), "FOLDERS lists the shared folder", (ph.get("shared") or {}).get("folders"))
            check(tree(p, True).get("selected") == "h:shared", "heading is highlighted", tree(p, True).get("selected"))
            # smoke: click into the page, type, wheel-scroll
            p.mouse.click(700, 500); p.keyboard.type("abc"); p.mouse.wheel(0, 300); time.sleep(0.5)
            check(((state(p).get("home") or {}).get("photos") or {}).get("pageTitle") == "Shared with me", "smoke: click, type, wheel keep the page")
            snap(s, p, f"c316s4-{b}-bob-shared", "dark")
            tg = state(p).get("targets") or {}
            t = f"shared:folder:{F}"
            if check(t in tg, "folder row has a click target", t):
                p.mouse.move(*tg[t][:2]); time.sleep(0.3); p.mouse.click(*tg[t][:2])
                def opened():
                    ph = (state(p).get("home") or {}).get("photos") or {}
                    return ph if ph.get("pageTitle") != "Shared with me" and F in str(ph.get("folder") or "") else None
                ph = wait(opened, 30) or {}
                check(bool(ph), "folder row opens the folder in the Library", ph.get("folder"))
        c.close()
    print("FAILS:", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)

if __name__ == "__main__":
    main()
