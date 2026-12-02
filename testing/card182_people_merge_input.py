#!/usr/bin/env python3
# Last updated: 2026-12-02T11:10:20Z
"""Real-input check of card 182 step 2 (person page + "This is also…" picker + Undo), as the FAMILY account bob.
Usage: card182_people_merge_input.py URL [--browser chromium|firefox] [--mock ~/.cache/mockups/card182-people/index.html]
Seed first: card182_people_merge_api_check.py URL --user bob --password bobspassword --pics DIR --owner ada
--owner-password adapassword (faces found). This script names one group "Mae" (API) when nobody is called Mae.
Per width 1280, 960, 640: Drive > Photos > People (photos:menu:view:people); open a not-named group (headings
"Faces N" over the faces, "Photos" over the pictures: people:faces-heading above people:photos-heading); ⋮ (people:more)
opens its menu; "This is also…" (people:also) opens the picker with Merge disabled; type Mae -> only Mae; pick
(people:pick:0) -> Merge enabled; Merge -> confirm; Merge (people:merge-confirm-go) -> bar "Merged … · Undo", People
one entry fewer; Undo (message-bar:action) -> "Merge undone", count back. Right-click a card -> its menu's
"This is also…" (people:ctx-merge) opens the picker. Smoke: click the list, wheel-scroll (a card moves), type in
the search box (query == "zz"). Shots <browser>-<w>-{list,page,menu,picker,confirm,undo}; with --mock also the
mockup frames mock-<n.k>.png (2.1 2.2 2.4 3.1 3.2 3.3 7.1). Exit 1 on any FAIL; missing data = FAIL."""
import json, os, sys, time

FRAMES = ["2.1", "2.2", "2.4", "3.1", "3.2", "3.3", "7.1"]


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0].rstrip("/"), opt("--browser", "chromium")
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
        mg = lambda: pp().get("merge") or {}
        count = lambda: len(pp().get("named") or []) + (pp().get("groups_total") or 0)
        def click(t, button=1):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1], button=button); time.sleep(0.8)  # targets are [centre x, centre y]
        s.sign_in("bob")
        J = {"content-type": "application/json"}
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        if not any((p.get("name") or "") == "Mae" for p in lst.get("people") or []):
            g = next((g for g in lst.get("groups") or [] if (g.get("count") or 0) >= 2), None)
            rec("seed: a group of 2+ to name Mae", g, list(lst.keys()))
            if g: s.ctx.request.post(s.base + f"/api/photos/people/{g['id']}/name", data=json.dumps({"name": "Mae"}), headers=J)
        s.open("drive", tab="photos"); time.sleep(6)
        for w in (1280, 960, 640):
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            try:
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)  # the last width's smoke click may open a card
                if not pp().get("named") and not pp().get("groups"):
                    click("photos:menu:view:people")
                for _ in range(30):  # Firefox: the list can still be loading on the first width
                    if count() > 1: break
                    time.sleep(0.5)
                before = count()
                rec(f"{w}: People has entries", before > 1, pp().get("groups_total"))
                s.shot(f"{br}-{w}-list")
                gs = pp().get("groups") or []
                i = next((i for i, g in enumerate(gs) if not g.get("name")), None)
                rec(f"{w}: a not-named group", i is not None, gs[:3])
                click(f"person:{len(pp().get('named') or []) + i}"); time.sleep(2)
                s.shot(f"{br}-{w}-page")
                fh, ph = tg().get("people:faces-heading"), tg().get("people:photos-heading")
                rec(f"{w}: Faces N heading above Photos heading", fh and ph and fh[1] < ph[1], (fh, ph))
                click("people:more"); s.shot(f"{br}-{w}-menu")
                rec(f"{w}: ⋮ menu rows", "people:menu-rename" in tg() and "people:menu-hide" in tg(), [t for t in tg() if "menu-" in t])
                s.pg.keyboard.press("Escape"); time.sleep(0.5)
                click("people:also")
                rec(f"{w}: picker open, Merge waits", mg().get("open") and not mg().get("can_merge"), mg())
                for _ in range(40):  # the alike list is still loading: typing now would be lost
                    if not mg().get("loading"): break
                    time.sleep(0.3)
                click("people:merge-search"); s.pg.keyboard.type("Mae"); time.sleep(1)
                if mg().get("query") != "Mae":  # logged, so a lost first click shows in the report
                    print(f"RETRY {w}: typed Mae but query is {mg().get('query')!r}; clicking the box again", flush=True)
                    click("people:merge-search"); s.pg.keyboard.press("Control+A"); s.pg.keyboard.type("Mae"); time.sleep(1)
                rec(f"{w}: typing Mae shows only Mae", [t.get("name") for t in mg().get("tiles") or []] == ["Mae"], mg().get("tiles"))
                click("people:pick:0")
                rec(f"{w}: Merge enabled after the pick", mg().get("can_merge"), mg())
                s.shot(f"{br}-{w}-picker")
                click("people:merge-go")
                rec(f"{w}: confirm shows", mg().get("confirm"), mg())
                s.shot(f"{br}-{w}-confirm")
                t0 = time.time(); click("people:merge-confirm-go")
                while time.time() - t0 < 15 and not mg().get("note"): time.sleep(0.3)  # the merge answer can take a few seconds
                print(f"merge answered after {time.time() - t0:.1f}s", flush=True); time.sleep(1)
                rec(f"{w}: bar Merged … · Undo", (mg().get("note") or "").startswith("Merged ") and mg().get("note_undo"), mg().get("note"))
                s.shot(f"{br}-{w}-undo")
                # The app stays on the kept person's page; back to the list: the Undo bar must stay (mockup 7.1).
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)
                rec(f"{w}: Undo bar still shows on the list", "message-bar:action" in tg() and mg().get("note_undo"), mg().get("note"))
                rec(f"{w}: People one entry fewer", count() == before - 1, (before, count()))
                t0 = time.time(); click("message-bar:action")
                while time.time() - t0 < 15 and mg().get("note") != "Merge undone": time.sleep(0.3)
                print(f"undo answered after {time.time() - t0:.1f}s", flush=True); time.sleep(1)
                rec(f"{w}: Merge undone", mg().get("note") == "Merge undone", mg().get("note"))
                rec(f"{w}: count back after Undo", count() == before, (before, count()))
                click("person:0", button=3); time.sleep(0.5)
                click("people:ctx-merge"); time.sleep(1)
                rec(f"{w}: right-click card > This is also… opens the picker", mg().get("open"), mg())
                s.pg.keyboard.press("Escape"); time.sleep(0.8)
                rec(f"{w}: Escape closes the picker", not mg().get("open"), mg())
                # Smoke: click into the list, wheel-scroll (a card moves), type in the search box.
                last = f"person:{max(0, count() - 1)}"
                y0 = (tg().get(last) or [0, 0])[1]
                s.click_xy(w / 2, 790); s.pg.mouse.move(w / 2, 600); s.pg.mouse.wheel(0, 600); time.sleep(1)
                y1 = (tg().get(last) or [0, 0])[1]
                rec(f"{w}: smoke wheel moves the cards", y1 != y0, (y0, y1))
                s.pg.mouse.wheel(0, -1200); time.sleep(0.5)
                click("workspace:search"); s.pg.keyboard.press("Control+A"); s.pg.keyboard.type("zz"); time.sleep(1)
                rec(f"{w}: smoke typed into search", (s.snapshot("home.photos.query") or "") == "zz", s.snapshot("home.photos.query"))
                for _ in range(2): s.pg.keyboard.press("Backspace")
                s.pg.keyboard.press("Escape"); time.sleep(1)
            except Exception as e:  # noqa: BLE001
                import traceback; traceback.print_exc(limit=4)
                rec(f"{w}: {e}", False)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        argv, extra = sys.argv[1:], {}
        if "--mock" in argv:
            i = argv.index("--mock"); extra["mock.html"] = open(os.path.expanduser(argv[i + 1]), "rb").read(); del argv[i:i + 2]
        d = os.path.expanduser("~/.cache/starbase-shots/v447")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), argv, f"/tmp/v447-{os.getpid()}", pyname="p.py", extra=extra, shots_to=d))
