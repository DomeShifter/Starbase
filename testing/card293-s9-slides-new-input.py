#!/usr/bin/env python3
"""Card 293 S9 real input: Slides File > New opens the shared New popup; Create opens ONE new tab; a double
click on Create makes one file. Run (SBK_BROWSER=firefox, SBK_LIGHT=1 for the other passes):
  ~/.claude/tools/starbase-browser-kit run c293s9 testing/card293-s9-slides-new-input.py
Exit 1 on FAIL; a missing menu target exits 3 (INVALID)."""
import json, sys, time
from starbase_browser import session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def loc(pg):
    # q.url is stale after a location.replace in this kit (card 293 s8): read the real address from the page
    try:
        return pg.evaluate("location.href")
    except Exception:
        return pg.url


def targets(p):
    got = json.loads(p.evaluate("async () => await window.starslides.wait(window.starslides.state())"))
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


def open_popup(s, p):
    before = set(targets(p))
    if not click_t(p, "menu:File") and not click_t(p, "File"):
        print("INVALID: no File menu target", sorted(before)[:30]); raise SystemExit(3)
    time.sleep(1)
    now = targets(p)
    cand = [k for k in now if k not in before and "new" in k.lower() and "templ" not in k.lower()]
    print("new menu targets:", cand, flush=True)
    if not cand:
        print("INVALID: no File > New target", sorted(set(now) - before)[:40]); raise SystemExit(3)
    check(not any("templ" in k.lower() for k in now), "File menu has no template row")
    xy = now[sorted(cand, key=len)[0]]
    p.mouse.click(xy[0], xy[1])
    time.sleep(1.5)
    t = targets(p)
    check("new:create" in t and "new:name" in t, "File > New shows the popup (name field + Create)")
    return t


with session() as s:
    tag = s.unique("s9")
    r = s.ctx.request.post(s.base + f"/api/new?kind=slides&name={tag}-deck&folder=&token=s9-{tag}")
    if not r.ok:
        print("INVALID: seed failed", r.status); raise SystemExit(3)
    made = r.json()
    fid = made.get("id") or made.get("file") or ""
    p = s.page
    s.goto(f"/slides/?file={fid}&test")
    time.sleep(4)
    t = open_popup(s, p)
    s.shot("c293s9-slides-popup")
    # single click
    pages = len(s.ctx.pages)
    p.mouse.click(*t["new:create"])
    grew = wait(lambda: len(s.ctx.pages) == pages + 1, 20)
    check(bool(grew), "Create opens a new tab")
    if grew:
        np = s.ctx.pages[-1]
        wait(lambda: "file=" in loc(np), 60)
        check("file=" in loc(np) and fid not in loc(np), f"the new tab is a different file ({loc(np).split('?')[-1][:40]})")
        check("file=" in loc(p) and fid in loc(p), "the old tab still shows the first file")
        np.close()
    # double click
    time.sleep(1)
    t = targets(p)
    if "new:create" not in t:
        t = open_popup(s, p)
    pages = len(s.ctx.pages)
    x, y = t["new:create"]
    p.mouse.dblclick(x, y)
    time.sleep(6)
    n = len(s.ctx.pages) - pages
    check(n == 1, f"double click on Create opens exactly one tab (got {n})")
    urls = {loc(q).split("file=")[-1] for q in s.ctx.pages[pages:]}
    check(len(urls) <= 1, f"double click made one file ({urls})")
sys.exit(1 if FAILS else 0)
