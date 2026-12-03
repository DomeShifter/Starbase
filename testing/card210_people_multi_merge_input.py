#!/usr/bin/env python3
"""Real-input check of card 210: tick several in Photos > People "Who else is this person?" and merge at once.
Usage: card210_people_multi_merge_input.py URL [--browser chromium|firefox]   (run once per browser)
Seed first as for card 182: card182_people_merge_api_check.py URL --user bob --password bobspassword --pics DIR
--owner ada --owner-password adapassword (faces found; needs 6+ not-named groups). This script names a group
"Janice Hyde" and one "Pauline" (API) when missing. At 1280x720, as bob:
 A. (now: Janice's page, 4 not-named only -> Merge 4 at once; A2 one not-named -> at once; C from Janice's
    page, Tab to Pauline, Space, Enter -> confirm, since only then a name goes. Old text:) open a not-named group's page > This is also… (people:also); tick Janice Hyde + 4 not-named tiles
    (people:pick:N) -> footer "Picked: Janice Hyde + 4 unnamed · …", button "Merge 5", tiles[].picked x5, a Clear
    target; shot <browser>-picked (compare with mock-210-after.png). Type "jan" -> picks still 5; clear the box
    -> 5 tiles ticked again. Untick one + tick it again (order). Merge 5 (people:merge-go) -> no question (no name
    goes), bar "Merged … into Janice Hyde · Undo", People 5 entries fewer; Undo -> "Merge undone", count back.
 B. again from a not-named page: tick Janice Hyde + Pauline -> Merge 2 -> the footer asks "Pauline will become
    Janice Hyde. Their name will go." (people:merge-names); shot <browser>-ask; Cancel keeps both ticks; Merge 2
    -> ask -> Merge (people:merge-names-go) -> bar, People 2 fewer; Undo -> count back, Pauline named again.
 C. keyboard (spec 5): open the picker, Tab until merge.focus == 0 (the search box comes first); Tab -> focus 1;
    Shift+Tab -> 0; shot <browser>-focus (a 2 px light ring on the focused tile, not the blue tick ring); Space ->
    ticked; Space -> unticked; Space, Enter -> one pick: the confirm opens (merge.confirm), the tile stays ticked;
    Escape -> back to the picker, pick kept; Escape -> picker closed (merge.open false), nothing merged.
 Smoke: wheel-scroll the picker list, click into it. Exit 1 on any FAIL; missing data = FAIL."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():  # ships this script + starbase_ui to the browser box (FW16 or CT105), runs it under Xvfb, pulls shots
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c210", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0].rstrip("/"), opt("--browser", "chromium")
    res = []
    VW_ = [1280]
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        mg = lambda: pp().get("merge") or {}
        count = lambda: len(pp().get("named") or []) + (pp().get("groups_total") or 0)
        named = lambda: [p.get("name") for p in pp().get("named") or []]
        def click(t, button=1):
            r = tg().get(t)
            if not r:
                s.shot(f"{br}-{VW_[0]}-missing-{t.replace(':', '_')}")
                raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1], button=button); time.sleep(0.8)
        def wait(f, secs=15):
            t0 = time.time()
            while time.time() - t0 < secs and not f(): time.sleep(0.3)
            return f()
        s.sign_in("bob")
        J = {"content-type": "application/json"}
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        have = {(p.get("name") or "") for p in lst.get("people") or []}
        free = [g for g in lst.get("groups") or [] if not g.get("name")]
        for nm in ("Janice Hyde", "Pauline"):
            if nm not in have and free:
                g = free.pop(0)
                s.ctx.request.post(s.base + f"/api/photos/people/{g['id']}/name", data=json.dumps({"name": nm}), headers=J)
        VW = int(opt("--width", "1280")); VW_[0] = VW
        s.pg.set_viewport_size({"width": VW, "height": 720})
        s.open("drive", tab="photos"); time.sleep(6)
        if "person:0" not in tg():  # the People view, not the photo grid (people data can load without it)
            if "photos:menu:view:people" not in tg() and "photos:menu" in tg():
                click("photos:menu"); wait(lambda: "photos:menu:view:people" in tg(), 5)
            click("photos:menu:view:people"); time.sleep(3)
        if "photos:menu:drawer" in tg() and "photos:menu" in tg():  # narrow window: the side menu is a drawer over the content
            print("NOTE drawer still open after choosing People: Escape closes it", flush=True)
            s.pg.keyboard.press("Escape"); time.sleep(1.5)
        rec("People view open (person:0 target)", wait(lambda: "person:0" in tg(), 15), sorted(k for k in tg() if k.startswith("photos:"))[:12])
        wait(lambda: count() > 1, 20)

        def open_picker(tag, who=None):
            if "people:back" in tg(): click("people:back"); time.sleep(1.5)
            if who:
                i = next((i for i, n in enumerate(named()) if n == who), None)
                rec(f"{tag}: {who}'s page to open", i is not None, named())
                click(f"person:{i}"); time.sleep(2)
            else:
                gs = pp().get("groups") or []
                i = next((i for i, g in enumerate(gs) if not g.get("name")), None)
                rec(f"{tag}: a not-named group to open", i is not None, gs[:3])
                click(f"person:{len(pp().get('named') or []) + i}"); time.sleep(2)
            click("people:also")
            rec(f"{tag}: picker loads", wait(lambda: mg().get("open") and not mg().get("loading")), mg().get("loading"))
            return mg().get("tiles") or []

        def merge_and_undo(tag, before, fewer):
            rec(f"{tag}: bar Merged … · Undo", wait(lambda: (mg().get("note") or "").startswith("Merged ") and mg().get("note_undo")), mg().get("note"))
            if "people:back" in tg(): click("people:back"); time.sleep(1.5)
            rec(f"{tag}: People {fewer} entries fewer", wait(lambda: count() == before - fewer), (before, count()))
            click("message-bar:action")
            rec(f"{tag}: Merge undone", wait(lambda: mg().get("note") == "Merge undone"), mg().get("note"))
            rec(f"{tag}: count back after Undo", wait(lambda: count() == before), (before, count()))

        # A. Janice's page: tick 4 not-named groups -> Merge 4 at once (no question), one Undo.
        before = count()
        tiles = open_picker("A", "Janice Hyde")
        un = [i for i, t in enumerate(tiles) if not t.get("name")][:4]
        rec("A: 4 not-named tiles", len(un) == 4, len(tiles))
        for i in un: click(f"people:pick:{i}")
        m = mg()
        rec("A: footer", (m.get("footer") or "").startswith("Picked: 4 unnamed · "), m.get("footer"))
        rec("A: Merge 4", m.get("merge_label") == "Merge 4" and len(m.get("picks") or []) == 4, m.get("merge_label"))
        rec("A: 4 ticked tiles + Clear", sum(1 for t in m.get("tiles") or [] if t.get("picked")) == 4 and "people:merge-clear" in tg(), m.get("picks"))
        s.shot(f"{br}-picked-{VW}")
        with open(os.path.join(s.outdir, f"{br}-targets-{VW}.json"), "w") as fh: json.dump({"targets": tg(), "merge": mg()}, fh)
        click(f"people:pick:{un[1]}"); click(f"people:pick:{un[1]}")
        rec("A: untick + tick again keeps 4", len(mg().get("picks") or []) == 4, mg().get("picks"))
        click("people:merge-search"); s.pg.keyboard.type("pau"); time.sleep(1)
        rec("A: typing in search works", mg().get("query") == "pau", mg().get("query"))
        rec("A: search keeps the picks", len(mg().get("picks") or []) == 4 and (mg().get("footer") or "").startswith("Picked: 4 unnamed"), mg().get("footer"))
        s.pg.keyboard.press("Control+A"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        rec("A: cleared search shows the ticks again", sum(1 for t in mg().get("tiles") or [] if t.get("picked")) == 4, mg().get("query"))
        r = tg().get("people:merge-list")
        rec("A: picker list target (smoke wheel)", bool(r), list(tg())[:8])
        if r: s.pg.mouse.move(r[0], r[1]); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
        click("people:merge-go")
        rec("A: no question, no confirm (no name goes)", not mg().get("ask_names") and not mg().get("confirm"), mg())
        merge_and_undo("A", before, 4)

        # A2. One not-named tick: Merge goes at once too (James 2026-12-03), Undo back.
        before = count()
        tiles = open_picker("A2", "Janice Hyde")
        u1 = next((i for i, t in enumerate(tiles) if not t.get("name")), None)
        rec("A2: a not-named tile", u1 is not None, len(tiles))
        click(f"people:pick:{u1}"); click("people:merge-go")
        rec("A2: no confirm for one not-named", not mg().get("confirm") and not mg().get("ask_names"), mg())
        merge_and_undo("A2", before, 1)

        # B. Two named people: the footer asks first.
        before = count()
        tiles = open_picker("B")
        time.sleep(1.0)  # let the list settle: a list that scrolls itself on opening fails the next check
        sr, p0 = tg().get("people:merge-search"), tg().get("people:pick:0")
        rec("B: list starts at the top (first tile below the search box)", sr and p0 and p0[1] > sr[1] + 20, (sr, p0))
        idx = {t.get("name"): i for i, t in enumerate(tiles)}
        rec("B: Janice and Pauline tiles", "Janice Hyde" in idx and "Pauline" in idx, list(idx)[:6])
        click(f"people:pick:{idx['Janice Hyde']}"); click(f"people:pick:{idx['Pauline']}")
        click("people:merge-go")
        rec("B: footer asks", mg().get("ask_names") and mg().get("names_line") == "Pauline will become Janice Hyde. Their name will go.", mg().get("names_line"))
        s.shot(f"{br}-ask")
        click("people:merge-names-cancel")
        rec("B: Cancel keeps both ticks", not mg().get("ask_names") and len(mg().get("picks") or []) == 2, mg())
        click("people:merge-go"); click("people:merge-names-go")
        merge_and_undo("B", before, 2)
        rec("B: Pauline named again", "Pauline" in named() and "Janice Hyde" in named(), named())

        # C. Keyboard: Tab / Shift+Tab, Space ticks, Enter = Merge, Escape steps back then closes.
        before = count()
        tiles = open_picker("C", "Janice Hyde")
        key = lambda k: (s.pg.keyboard.press(k), time.sleep(0.6))
        for _ in range(6):
            if mg().get("focus") == 0: break
            key("Tab")
        rec("C: Tab reaches the first tile", mg().get("focus") == 0, mg().get("focus"))
        key("Tab"); rec("C: Tab -> next tile", mg().get("focus") == 1, mg().get("focus"))
        key("Shift+Tab"); rec("C: Shift+Tab -> back", mg().get("focus") == 0, mg().get("focus"))
        s.shot(f"{br}-focus")
        key("Space"); rec("C: Space ticks", len(mg().get("picks") or []) == 1, mg().get("picks"))
        key("Space"); rec("C: Space unticks", not mg().get("picks"), mg().get("picks"))
        pau = next((i for i, t in enumerate(tiles) if t.get("name") == "Pauline"), None)
        for _ in range(len(tiles)):
            if pau is None or mg().get("focus") == pau: break
            key("Tab")
        rec("C: Tab reaches Pauline", pau is not None and mg().get("focus") == pau, (pau, mg().get("focus")))
        key("Space"); key("Enter")
        rec("C: Enter opens the confirm (Pauline's name would go), tick kept", mg().get("confirm") and len(mg().get("picks") or []) == 1, mg())
        key("Escape")
        rec("C: Escape -> back to the picker, pick kept", mg().get("open") and not mg().get("confirm") and len(mg().get("picks") or []) == 1, mg())
        key("Escape")
        rec("C: Escape closes the picker, nothing merged", not mg().get("open") and count() == before, (mg().get("open"), count(), before))
    print(f"{sum(res)}/{len(res)} PASS", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
