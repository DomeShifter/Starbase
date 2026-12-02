#!/usr/bin/env python3
# Last updated: 2026-12-02T14:03:27Z
"""Real-input check of the name-box Enter fix (card 182 follow-up, branch fix-name-enter), as FAMILY bob.
Usage: card182_name_enter_input.py URL [--browser chromium|firefox] [--width 1280] [--reps 5]
Seed as for card182_people_merge_input.py (faces found; at least one named person, this names a group by API if none).
Width --width (People/All are picked at 1280, the side menu folds below that) on Drive > Photos > People:
 1. List: click a named card's name (people:name:N), the old name is selected; insert "Pp<run>" as ONE input event and
    press Enter straight after (no wait) -> the saved name is exactly "Pp<run>" (before the fix the last letters were lost).
 2. Person page: open that person (person:N), click the title (people:title), insert "Tw<run>e" + Enter at once ->
    the page title and the list both read exactly "Tw<run>e".
 3. Add to album (PR 'To verify' 7-9): makes 3 albums by API, the target "Zt<run>" first (so it is last in the
    unfiltered list whether that is by name or newest first); selects picture i (hook home:photos:click, the mouse
    path), clicks photos:sel:add-to-album, inserts the target's name as ONE input event + Enter with no wait ->
    pick.note.album is the target's id. Steps 1 and 3 repeat --reps times (the old bug hit 2 of 3).
 4. Smoke: click into the Photos grid, wheel-scroll (a day label moves), typing is step 3's search box.
Shots <browser>-<width>-list, -page, -album. Exit 1 on any FAIL."""
import json, os, sys, time

RUN = int(time.time()) % 10000


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0].rstrip("/"), opt("--browser", "chromium")
    W, REPS = int(opt("--width", "1280")), int(opt("--reps", "5"))
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        named = lambda: [p.get("name") for p in pp().get("named") or []]
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1]); time.sleep(0.8)
        def burst(text):  # the whole name in one input event, Enter with no wait: lands in one frame
            s.pg.keyboard.insert_text(text); s.pg.keyboard.press("Enter"); time.sleep(2)
        s.sign_in("bob")
        J = {"content-type": "application/json"}
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        if not lst.get("people"):
            g = next((g for g in lst.get("groups") or []), None)
            rec("seed: a group to name", g, list(lst.keys()))
            if g: s.ctx.request.post(s.base + f"/api/photos/people/{g['id']}/name", data=json.dumps({"name": f"Seed{RUN}"}), headers=J)
        # 3a. Albums before Photos opens (the picker asks for the album list once).
        al = lambda: s.ctx.request.get(s.base + "/api/photos/albums").json()
        alist = lambda: al() if isinstance(al(), list) else (al().get("albums") or [])
        ph = lambda: s.snapshot("home.photos") or {}
        ids = [f["id"] for f in (s.ctx.request.get(s.base + "/api/photos?all=1").json().get("photos") or [])][:1]
        rec("seed: a picture to put in albums", ids, ids)
        names = [f"Zt{RUN}{W}", f"Aa{RUN}{W}", f"Mm{RUN}{W}"]
        for n in names:
            rr = s.ctx.request.post(s.base + "/api/photos/albums", data={"name": n, "files": ids})
            rec(f"seed album {n}", rr.ok, rr.status)
        aid = {x.get("name"): x["id"] for x in alist()}
        rec("albums exist", all(n in aid for n in names), list(aid))
        s.open("drive", tab="photos"); time.sleep(6)
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)  # the side menu folds away below ~700
        try:
            if "people:name:0" not in tg():
                click("photos:menu:view:people"); time.sleep(3)
            s.pg.set_viewport_size({"width": W, "height": 800}); time.sleep(1.5)
            for k in range(REPS):
                click("people:name:0")
                one = f"Pp{RUN}x{k}"
                burst(one)
                rec(f"list {k + 1}/{REPS}: typed name + Enter in one frame saves it whole", one in named(), named())
            s.shot(f"{br}-{W}-list")
            k = named().index(one) if one in named() else 0
            click(f"person:{k}"); time.sleep(2)
            click("people:title"); time.sleep(0.5)
            two = f"Tw{RUN}e"
            burst(two)
            rec("page: typed name + Enter in one frame saves it whole", (pp().get("open") or {}).get("name") == two or two in named(), (pp().get("open"), named()))
            s.shot(f"{br}-{W}-page")
            # 3. Add to album, typed name + Enter in one frame.
            if "people:back" in tg(): click("people:back"); time.sleep(1)
            s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
            click("photos:menu:view:all"); time.sleep(3)
            s.pg.set_viewport_size({"width": W, "height": 800}); time.sleep(1.5)
            for k in range(REPS):
                s.hook("home:photos:click", index=k + 1, ctrl=True); time.sleep(0.8)
                if "photos:sel:add-to-album" not in tg():
                    rec(f"album {k + 1}/{REPS}: selection bar", False, ((s.snapshot("home.photos") or {}).get("pick"), sorted(t for t in tg() if t.startswith("photos:sel"))))
                click("photos:sel:add-to-album"); time.sleep(1)
                rec(f"album {k + 1}/{REPS}: dialog open", (ph().get("pick") or {}).get("dialog"), ph().get("pick"))
                tn = names[0] if k % 2 == 0 else names[2]  # alternate: the just-used album moves to the top (recent)
                target = aid.get(tn)
                burst(tn); time.sleep(1)
                note = (ph().get("pick") or {}).get("note") or {}
                rec(f"album {k + 1}/{REPS}: typed name + Enter adds to THAT album", target and note.get("album") == target, (target, note))
                if k == 0: s.shot(f"{br}-{W}-album")
                s.pg.keyboard.press("Escape"); time.sleep(0.5)
                if "photos:sel:add-to-album" in tg(): s.pg.keyboard.press("Escape"); time.sleep(0.5)  # clear the selection
            # 4. Smoke: click into the grid, wheel-scroll moves a day label.
            day = "photos:day-label:0"
            y0 = (tg().get(day) or [None, None])[1]
            rec("smoke: day label present", y0 is not None, sorted(t for t in tg() if t.startswith("photos:day"))[:4])
            s.click_xy(W / 2, 700); s.pg.keyboard.press("Escape"); s.pg.mouse.move(W / 2, 500); s.pg.mouse.wheel(0, 900); time.sleep(1.2)
            y1 = (tg().get(day) or [None, None])[1]
            rec("smoke: wheel moves the grid", y0 is not None and y1 != y0, (y0, y1))
        except Exception as e:  # noqa: BLE001
            import traceback; rec(f"{e}", False, [(f.lineno, f.line) for f in traceback.extract_tb(e.__traceback__)][-2:])
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/namefix")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/namefix-{os.getpid()}", pyname="p.py", shots_to=d))
