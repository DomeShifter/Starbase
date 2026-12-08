#!/usr/bin/env python3
"""Card 293 S8 real input: File > New in the Sheets and Docs editors opens the shared New popup; Create opens
the new file in a NEW tab; the old ?new=1 links go to Drive. Chromium + Firefox via the kit:
  ~/.claude/tools/starbase-browser-kit run c293s8 testing/card293-s8-editor-new-input.py
Exit 1 on any FAIL; a menu item that cannot be found exits 3 (INVALID, the test is broken)."""
import json, sys, time
from starbase_browser import session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def hook(p):
    return "(window.starsheets||window.stardocs)"


def targets(p):
    h = hook(p)
    got = json.loads(p.evaluate(f"async () => await {h}.wait({h}.state())"))
    return (got.get("ok") or {}).get("targets") or {}


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def click_t(p, name):
    xy = wait(lambda: targets(p).get(name), 15)
    if not xy:
        return False
    p.mouse.click(xy[0], xy[1])
    return True


def seed(s, kind, stem):
    r = s.ctx.request.post(s.base + f"/api/new?kind={kind}&name={stem}&folder=&token=s8-{stem}")
    if not r.ok:
        raise SystemExit(3)
    return r.json()


def one(s, label, kind, stem, path):
    p = s.page
    made = seed(s, kind, stem)
    fid = made.get("id") or made.get("file") or ""
    print("seeded", label, json.dumps(made)[:120], flush=True)
    s.goto(f"{path}?file={fid}&test" if fid else path + "?test")
    time.sleep(3)
    before = set(targets(p))
    if not click_t(p, "menu:File") and not click_t(p, "File"):
        print("INVALID: no File menu target", sorted(before)[:30]); raise SystemExit(3)
    time.sleep(1)
    now = targets(p)
    cand = [k for k in now if k not in before and "new" in k.lower() and "templ" not in k.lower()]
    print("new menu targets:", cand, flush=True)
    if not cand:
        print("INVALID: no File > New target", sorted(set(now) - before)[:40]); raise SystemExit(3)
    xy = now[sorted(cand, key=len)[0]]
    p.mouse.click(xy[0], xy[1])
    time.sleep(1.5)
    t = targets(p)
    check("new:create" in t and "new:name" in t, f"{label}: File > New shows the popup (name field + Create)")
    check(not any("templ" in k.lower() for k in now), f"{label}: File menu has no template row")
    s.shot(f"c293s8-{label}-popup")
    xy = t.get("new:create")
    if not xy:
        return
    pages = len(s.ctx.pages)
    p.mouse.click(xy[0], xy[1])
    grew = wait(lambda: len(s.ctx.pages) == pages + 1, 20)
    check(bool(grew), f"{label}: Create opens a new tab")
    if grew:
        np = s.ctx.pages[-1]
        wait(lambda: "file=" in np.url, 60)
        print("DIAG new tab closed:", np.is_closed(), "url:", np.url, "| editor targets:", sorted(k for k in targets(p) if k.startswith("new:")), "| pages:", [q.url[-40:] for q in s.ctx.pages], flush=True)
        check("file=" in np.url, f"{label}: the new tab is the new file ({np.url.split('?')[-1][:40]})")
        check("file=" in p.url and fid in p.url, f"{label}: the old tab still shows the first file")
        np.close()


def redirect(s, label, path, kind):
    p = s.page
    navs = []
    def on_nav(fr):
        if fr == p.main_frame:
            navs.append(fr.url)
    p.on("framenavigated", on_nav)
    p.goto(s.base + path + "?new=1", wait_until="commit")
    # p.url is stale after a location.replace in this kit; read the real address from the page.
    ok = wait(lambda: "/docs" not in p.evaluate("location.pathname") and "new=1" not in p.evaluate("location.search"), 150)
    time.sleep(2)
    p.remove_listener("framenavigated", on_nav)
    here = p.evaluate("location.pathname + location.search")
    print("DIAG redirect navs:", [u[-40:] for u in navs], "now:", here, flush=True)
    check(bool(ok) and any(f"new={kind}" in u for u in navs), f"{label}: ?new=1 goes to Drive's new={kind} popup ({here})")


with session() as s:
    tag = s.unique("s8")
    one(s, "sheets", "sheet", f"{tag}-sheet", "/")
    one(s, "docs", "doc", f"{tag}-doc", "/docs/")
    redirect(s, "sheets", "/", "sheet")
    redirect(s, "docs", "/docs/", "doc")
sys.exit(1 if FAILS else 0)
