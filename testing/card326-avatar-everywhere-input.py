#!/usr/bin/env python3
"""Card 326 real check: a person with a profile picture sees it (drawn as an image, not a letter) at the
top right of every app: Drive, Photos, Kanban, Notes, Sheets, Docs, Slides. Read from the test state
`avatar_kinds` (name -> "image" | "letter"). Drive is the positive control.
Run with the browser kit (Chromium, then Firefox):  starbase-browser-kit run c326 testing/card326-avatar-everywhere-input.py"""
import json, sys, time
from starbase_browser import session

FAILS = []
PNG_JS = """async () => { const c = document.createElement('canvas'); c.width = 64; c.height = 64;
  const g = c.getContext('2d'); g.fillStyle = '#d33'; g.fillRect(0, 0, 64, 64);
  return await new Promise(r => c.toBlob(b => r(b), 'image/png')).then(b => b.arrayBuffer()).then(a => Array.from(new Uint8Array(a))); }"""


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def kinds(page):
    hook = page.evaluate("['starsheets','stardocs','starslides'].find(h => window[h])")
    got = json.loads(page.evaluate(f"async () => await {hook}.wait({hook}.state())"))
    st = got.get("ok") or {}
    return st.get("avatar_kinds") or (st.get("shell") or {}).get("avatar_kinds") or {}


with session() as s:
    pg = s.page
    s.goto("/?test")
    data = pg.evaluate(PNG_JS)
    r = pg.request.post(s.base + "/api/avatar", data=bytes(data), headers={"Content-Type": "application/octet-stream"})
    check(r.status in (200, 201, 204), f"setup: picture saved for {s.user} (status {r.status})")
    got = pg.request.get(s.base + f"/api/avatar/{s.user}")
    check(got.status == 200, f"setup: server returns the picture (status {got.status})")
    pages = {"drive": "/?app=drive&test", "photos": "/?app=photos&test", "kanban": "/?app=kanban&test", "notes": "/?app=notes&test"}
    for kind, app in (("sheet", "sheets"), ("doc", "docs"), ("slides", "slides")):
        t = int(time.time() * 1000)
        r = pg.request.post(s.base + f"/api/new?kind={kind}&name=c326-{app}-{t}&folder=&token=c326{t}")
        folder = {"sheets": "/", "docs": "/docs/", "slides": "/slides/"}[app]
        pages[app] = folder + "?file=" + r.json()["id"] + "&test"
    for app, path in pages.items():
        s.goto(path)
        mine = {}
        for _ in range(40):
            mine = kinds(pg)
            if "image" in mine.values():
                break
            time.sleep(0.5)
        s.shot(f"c326-{app}")
        print(f"INFO {app} avatar_kinds {mine}", flush=True)
        check("image" in mine.values() and "Claude" in mine and mine["Claude"] == "image", f"{app}: your picture is drawn as an image at the top right")
print("FAILS:", FAILS)
sys.exit(1 if FAILS else 0)
