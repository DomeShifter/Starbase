#!/usr/bin/env python3
# Last updated: 2026-12-02T12:35:46Z
"""Real-input check of card 182 step 3 (naming list + "already exists" + rename selects the old name), as FAMILY bob.
Usage: card182_naming_input.py URL [--browser chromium|firefox] [--mock ~/.cache/mockups/card182-people/index.html]
Seed as for card182_people_merge_input.py (faces found; this names one group "Mae" by API if nobody is Mae).
Per width 1280, 960, 640 on Drive > Photos > People: click a not-named card's "Add a name" (people:name:N), type
Mae -> list rows == ["Mae", 'New person "Mae"'] with Mae highlighted (people:name-row:0, Merge tag); click it ->
"Mae already exists" / "Join these N pictures into Mae? You can undo this."; Merge (people:exists-go) -> bar
"Merged … · Undo", one entry fewer; Undo -> count back. Name the same group Mae + Enter -> the same question; Keep
separate (people:exists-cancel) -> two Maes, count unchanged. Rename that second Mae: click its name -> the box
holds "Mae" all selected; type Zo<w><b><run> -> text is exactly that (typed over); Enter -> saved. Smoke: wheel-scroll
the list. Shots <browser>-<w>-{typing,exists,merged,two,rename}; --mock adds mock-5.1/5.2/5.3. Exit 1 on any FAIL."""
import json, os, sys, time

FRAMES = ["5.1", "5.2", "5.3"]
RUN = int(time.time()) % 10000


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
        nm = lambda: pp().get("naming") or {}
        named = lambda: [p.get("name") for p in pp().get("named") or []]
        count = lambda: len(pp().get("named") or []) + (pp().get("groups_total") or 0)
        def click(t, button=1):
            vw, vh = s.pg.viewport_size["width"], s.pg.viewport_size["height"]
            for _ in range(12):  # bring the card into view: the smoke wheel of the last width leaves the list scrolled
                r = tg().get(t)
                if r and 180 < r[1] < vh - 40: break  # above ~180 the Menu/People header covers the list
                s.pg.mouse.move(vw / 2, vh / 2); s.pg.mouse.wheel(0, 300 if r and r[1] >= vh - 40 else -300); time.sleep(0.6)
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
                if not pp().get("named") and not pp().get("groups"):
                    click("photos:menu:view:people"); time.sleep(3)
                def group_card():
                    gs = pp().get("groups") or []
                    i = next((i for i, g in enumerate(gs) if not g.get("name")), None)
                    if i is None: raise AssertionError("no not-named group")
                    return len(pp().get("named") or []) + i
                before = count()
                rec(f"{w}: People has entries", before > 1, before)
                n = group_card()
                click(f"people:name:{n}")
                rec(f"{w}: name box open", pp().get("editing"), pp().get("editing"))
                s.pg.keyboard.type("Mae"); time.sleep(0.8)
                rows = nm().get("rows")
                rec(f"{w}: list = Mae then New person last", rows == ["Mae", "New person \u201cMae\u201d"] and nm().get("pick") == 0, rows)
                rec(f"{w}: list rows have targets", "people:name-row:0" in tg() and "people:name-list" in tg(), [t for t in tg() if "name-" in t])
                s.shot(f"{br}-{w}-typing")
                click("people:name-row:0")
                ex = nm().get("exists") or {}
                rec(f"{w}: Mae already exists", ex.get("title") == "Mae already exists" and (ex.get("body") or "").endswith("into Mae? You can undo this."), ex)
                s.shot(f"{br}-{w}-exists")
                click("people:exists-go"); time.sleep(2.5)
                rec(f"{w}: bar Merged … · Undo", (mg().get("note") or "").startswith("Merged ") and mg().get("note_undo"), mg().get("note"))
                rec(f"{w}: one entry fewer", count() == before - 1, (before, count()))
                s.shot(f"{br}-{w}-merged")
                click("message-bar:action"); time.sleep(2.5)
                rec(f"{w}: count back after Undo", count() == before, (before, count()))
                # Keep separate: exact name + Enter asks the same, then a second Mae.
                n = group_card(); gid = (pp().get("groups") or [])[n - len(pp().get("named") or [])].get("id")
                maes = {p.get("id") for p in pp().get("named") or [] if p.get("name") == "Mae"}
                click(f"people:name:{n}"); s.pg.keyboard.type("Mae")
                for _ in range(20):  # wait for the suggestion list (Firefox 640 was slower than 0.5 s after Undo)
                    if nm().get("rows"): break
                    time.sleep(0.25)
                rec(f"{w}: list shown before Enter", nm().get("rows"), nm())
                s.pg.keyboard.press("Enter"); time.sleep(0.8)
                rec(f"{w}: Enter on an exact name asks", (nm().get("exists") or {}).get("title") == "Mae already exists", nm())
                click("people:exists-cancel"); time.sleep(2.5)
                rec(f"{w}: Keep separate makes a second Mae", named().count("Mae") == 2 and count() == before, (named(), count()))
                s.shot(f"{br}-{w}-two")
                # Rename types over the selected old name.
                k = next((j for j, p in enumerate(pp().get("named") or []) if p.get("name") == "Mae" and p.get("id") not in maes), None)  # naming gives the group a new person id
                rec(f"{w}: the second Mae is on the list", k is not None, gid)
                click(f"people:name:{k}"); time.sleep(0.5)
                rec(f"{w}: rename box holds the old name", pp().get("editing") and nm().get("text") == "Mae", (pp().get("editing"), nm().get("text")))
                zo = f"Zo{w}{br[0]}{RUN}"  # unique per run: an earlier run's Zo name would trigger "already exists"
                s.pg.keyboard.type(zo); time.sleep(0.5)
                rec(f"{w}: typing replaced the selected name", nm().get("text") == zo, nm().get("text"))
                s.shot(f"{br}-{w}-rename")
                s.pg.keyboard.press("Enter"); time.sleep(2)
                rec(f"{w}: renamed", zo in named() and named().count("Mae") == 1, named())
                last = f"person:{max(0, count() - 1)}"
                y0 = (tg().get(last) or [0, 0])[1]
                s.pg.mouse.move(w / 2, 600); s.pg.mouse.wheel(0, 600); time.sleep(1)
                rec(f"{w}: smoke wheel moves the cards", (tg().get(last) or [0, 0])[1] != y0, y0)
                s.pg.mouse.wheel(0, -1200); time.sleep(0.5)
            except Exception as e:  # noqa: BLE001
                import traceback; rec(f"{w}: {e}", False, [(f.lineno, f.line) for f in traceback.extract_tb(e.__traceback__)][-2:])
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
        d = os.path.expanduser("~/.cache/starbase-shots/c182p3")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), argv, f"/tmp/c182p3-{os.getpid()}", pyname="p.py", extra=extra, shots_to=d))
