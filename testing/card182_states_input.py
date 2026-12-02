#!/usr/bin/env python3
# Last updated: 2026-12-02T12:49:58Z
"""Real-input check of card 182 PR 6 (People empty / off / loading pages). NOT run by the build helper.
Usage: card182_states_input.py URL [--browser chromium|firefox] [--widths 1280,640] [--mock MOCKUP.html]
(seed first as for card182_people_merge_input.py: owner ada / adapassword, family bob / bobspassword).
Owner ada, per width: face recognition turned OFF (API POST api/photos/faces {"on": false}), Drive > Photos > People
(photos:menu:view:people): view "off", heading empty:people-off, outlined Open Settings (empty:people-off:second).
Click it -> the Settings dialog opens on Photos with the Face recognition switch (settings:faces) inside the window
(scrolled to it). Click the switch -> on; close Settings (Escape) -> People reads again: view leaves "off"
(loading / empty / list) with no reload. Family bob with faces off: same heading, line "Ask the server's owner to
turn it on.", NO empty:people-off:second target. Loading/empty are checked from the snapshot words when they show
(view "loading": people:progress + people:loading-cards; "empty": Scan now = empty:people-empty:second).
Smoke: wheel-scroll the page. --mock: frames 7.3 7.4 7.5 7.6 7.7. Shots <browser>-<w>-{off,settings,after,family}.
"""
import os, sys, time

FRAMES = ("7.3", "7.4", "7.5", "7.6", "7.7")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    widths = [int(x) for x in a[a.index("--widths") + 1].split(",")] if "--widths" in a else [1280, 640]
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        if os.path.exists("mock.html"):
            s.pg.set_viewport_size({"width": 1600, "height": 1000})
            s.pg.goto("file://" + os.path.abspath("mock.html")); time.sleep(2)
            for f in FRAMES:
                n, k = (int(x) for x in f.split("."))
                loc = s.pg.locator(".frames").nth(n - 1).locator("figure").nth(k - 1).locator(".app").first
                loc.screenshot(path=f"shots/mock-{f}.png")
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        view = lambda: pp().get("view")
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1]); time.sleep(0.8)
        def wait(f, secs=10):
            t = time.time()
            while time.time() - t < secs:
                if f(): return True
                time.sleep(0.4)
            return False
        def open_people():
            """1280/960: the left column row. 640: the row lives in the Menu drawer (photos:menu), closed with Escape."""
            if "photos:menu:view:people" not in tg() and "photos:menu" in tg():
                click("photos:menu"); wait(lambda: "photos:menu:view:people" in tg(), 5)
            click("photos:menu:view:people")
            if "photos:menu:drawer" in tg():
                s.pg.keyboard.press("Escape"); time.sleep(0.8)
                if "photos:menu:drawer" in tg(): raise AssertionError("Escape did not close the Menu drawer")
        def faces(on):
            return s.pg.evaluate("""async on => (await fetch('api/photos/faces', {method: 'POST', credentials: 'include',
                headers: {'content-type': 'application/json'}, body: JSON.stringify({on})})).status""", on)
        for who in ("ada", "bob"):
            s.sign_in(who)
            s.open("drive", tab="photos"); time.sleep(6)
            if who == "ada":  # fetch needs the app page (relative URL), then open again to read the new state
                rec("ada faces off via API", faces(False) == 200)
                s.open("drive", tab="photos"); time.sleep(6)
            for w in widths:
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                shot = lambda k: s.shot(f"{br}-{w}-{k}")
                try:
                    if "people:back" in tg(): click("people:back")
                    # view() is a state word (always set), so open People unless its page is drawn.
                    shown = lambda: any(k.startswith(("empty:people", "person:", "people:")) for k in tg())
                    if not shown(): open_people()
                    wait(lambda: view() == "off" and "empty:people-off" in tg())
                    rec(f"{who} {w} People page drawn", "empty:people-off" in tg(), sorted(k for k in tg() if "people" in k)[:8])
                    off = pp().get("off_page") or {}
                    rec(f"{who} {w} off page", view() == "off" and off.get("heading") == "Face recognition is off", off)
                    if who == "bob":
                        shot("family")
                        rec(f"bob {w} no button", "empty:people-off:second" not in tg() and off.get("button") is None, off)
                        rec(f"bob {w} line", off.get("line") == "Ask the server's owner to turn it on.", off.get("line"))
                        continue
                    shot("off")
                    rec(f"ada {w} Open Settings", off.get("button") == "Open Settings" and "empty:people-off:second" in tg(), off)
                    click("empty:people-off:second"); wait(lambda: "settings:faces" in tg())
                    r = tg().get("settings:faces"); shot("settings")
                    rec(f"ada {w} switch visible", bool(r) and 0 <= r[1] <= 800, r)
                    click("settings:faces"); time.sleep(1.5)
                    s.pg.keyboard.press("Escape"); time.sleep(0.5)
                    rec(f"ada {w} page updates after close", wait(lambda: view() not in (None, "off")), view())
                    shot("after")
                    v = view()
                    if v == "loading":
                        rec(f"ada {w} loading parts", "people:loading-cards" in tg(), pp().get("scan"))
                    elif v == "empty":
                        rec(f"ada {w} Scan now", "empty:people-empty:second" in tg())
                    # Smoke (NO SILENT PASS): wait for the list, type into a name box, wheel-scroll the cards.
                    rec(f"ada {w} list shows after the scan", wait(lambda: view() == "list", 120), view())
                    gs = pp().get("groups") or []
                    gi = next((i for i, g in enumerate(gs) if not g.get("name")), None)
                    if gi is None:
                        rec(f"ada {w} a not-named card to type into", False, "no not-named group")
                    else:
                        click(f"people:name:{len(pp().get('named') or []) + gi}")
                        s.pg.keyboard.type("Zq"); time.sleep(0.8)
                        rec(f"ada {w} typing reaches the name box", (pp().get("naming") or {}).get("text") == "Zq", pp().get("naming"))
                        s.pg.keyboard.press("Escape"); time.sleep(0.8)
                    cards = sorted(k for k in tg() if k.startswith("person:"))
                    if not cards: raise AssertionError("no person: cards to scroll")
                    # A short window so the few seeded cards overflow (at 800 px they all fit and nothing can scroll).
                    s.pg.set_viewport_size({"width": w, "height": 360}); time.sleep(1.5)
                    y0 = tg()[cards[0]][1]
                    s.pg.mouse.move(w / 2, 250); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                    rec(f"ada {w} wheel scrolls the list (360 tall)", tg().get(cards[0], [0, y0])[1] != y0, (y0, tg().get(cards[0])))
                    s.pg.set_viewport_size({"width": w, "height": 800})
                    faces(False); open_people() if view() is None else None
                    s.pg.reload(); time.sleep(6)
                except Exception as e:
                    rec(f"{who} {w} error", False, e)
    print("ALL PASS" if res and all(res) else "SOME FAIL", flush=True)
    return 0 if res and all(res) else 1


if __name__ == "__main__":
    if "--remote" in sys.argv:
        sys.exit(main())
    else:
        import starbase_ui as ui
        argv, extra = sys.argv[1:], {}
        if "--mock" in argv:
            i = argv.index("--mock"); extra["mock.html"] = open(os.path.expanduser(argv[i + 1]), "rb").read(); del argv[i:i + 2]
        d = os.path.expanduser("~/.cache/starbase-shots/v452")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), argv, f"/tmp/c182p6-{os.getpid()}", pyname="p.py", extra=extra, shots_to=d))
