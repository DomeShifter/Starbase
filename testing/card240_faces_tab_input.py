#!/usr/bin/env python3
"""Card 240 slice 2 real-input check: a person's page has "Photos N | Faces N" tabs; Faces is a
virtual grid with a sort, a count and pinned tabs. Run through the browser kit after seeding
people with ~/.claude/tools/starbase-seed-people.sh URL (4 people x 4 faces; user bob):
    SBK_BROWSER=chromium starbase-browser-kit run p240b-faces testing/card240_faces_tab_input.py
Asserts each step from the test hook; any miss exits 1. Smoke: click, type, wheel-scroll."""
import sys, time
sys.path.insert(0, __import__("os").path.expanduser("~/.claude/tools"))
from starbase_ui import Session

def page(s):
    return (s.snapshot("photos") or {}).get("people", {}).get("page", {})

def need(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        sys.exit(1)

with Session(theme="dark") as s:
    s.sign_in("bob", "bobspassword")
    s.open("photos", tab="people")
    s.wait_for(lambda: (s.snapshot("photos") or {}).get("people", {}).get("named"), secs=60)
    s.click("person:0")
    p = s.wait_for(lambda: page(s).get("faces_total", 0) > 0 and page(s), secs=30)
    need(p and p["tab"] == "photos", f"page opens on Photos: {p}")
    tabs = s.hook("people:tabs")
    need(bool(tabs), "tab strip drawn")
    s.shot("240-photos-tab")
    # Faces tab: the tab target is "tab:Faces N".
    s.click(f"tab:Faces {p['faces_total']}")
    p = s.wait_for(lambda: page(s).get("tab") == "faces" and page(s).get("held", 0) > 0 and page(s), secs=30)
    need(bool(p), f"Faces tab loads its first page: {page(s)}")
    need(p["held"] == p["total"] == p["faces_total"], f"all {p['total']} faces held, drawn {p['faces_drawn']}")
    need(p["sort"] == "sure", "least sure first by default")
    need(bool(s.hook("people:faces-count")), "count line shown")
    if p["total"] <= 3:
        need(bool(s.hook("people:faces-note")), "few-faces note shown")
    # Sort: Newest asks again.
    s.click("people:faces-sort")
    s.click_text("Newest")
    p = s.wait_for(lambda: page(s).get("sort") == "new" and page(s).get("held", 0) > 0 and page(s), secs=30)
    need(bool(p), "Newest re-asks the faces")
    s.shot("240-faces-tab")
    # Smoke: wheel-scroll the grid, the tabs stay put; click a face opens its picture.
    t0 = s.hook("people:tabs")
    g = s.hook("people:faces-grid")
    s.pg.mouse.move(g["x"] + 40, g["y"] + 40)
    s.pg.mouse.wheel(0, 400)
    time.sleep(0.8)
    need(s.hook("people:tabs") == t0, "tabs pinned while the grid scrolls")
    s.click("face:0")
    need(bool(s.wait_for(lambda: (s.snapshot("photos") or {}).get("viewer"), secs=15)), "a face opens its picture")
    s.pg.keyboard.press("Escape")
    # Type: rename box on the title still takes typing.
    s.click("people:title")
    s.pg.keyboard.type("x")
    s.pg.keyboard.press("Escape")
    print("ALL PASS", flush=True)
