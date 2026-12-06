#!/usr/bin/env python3
"""Real-input check of card 257 slice 3: Photos > People changes show AT ONCE, the server's answer reconciles, a refused
change is undone with a message. Usage: card257_people_instant_input.py URL [--browser chromium|firefox]
Seed first (shell, as bob): starbase-seed-people.sh URL  (4 people with faces). Per width 1280 and 640 (dark), the server
reply is held back (Playwright route, released after the check) so "at once" is proven by the screen changing while the call is still out:
 N. click people:name:N on a not-named card, type a name, Enter -> the name is in the Named list within 1 s while
    home.photos.people.instant.pending == 1; the delayed reply leaves it there.
 M. open a not-named person, This is also (people:also), tick another, Merge -> at once one entry fewer and the kept one's
    count is the sum, pending 1; after the reply the counts equal the server's (API).
 R. open a person's Faces tab, select a face, Remove, Yes -> the faces total drops at once.
 F. the merge call answers 500 {"error": "Face recognition is busy"} -> at once one fewer, then back to the old counts,
    instant.last_failed == "Couldn't merge: Face recognition is busy. Nothing changed.", nothing merged on the server.
 Reload -> the screen's entries equal the API. Smoke: wheel-scroll the People list, click into a card.
Exit 1 on any FAIL."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c257", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
        return ok

    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        ins = lambda: pp().get("instant") or {}
        mg = lambda: pp().get("merge") or {}
        pg = lambda: pp().get("page") or {}
        cards = lambda: {c["id"]: c for c in (pp().get("named") or []) + (pp().get("groups") or [])}
        J = {"content-type": "application/json"}
        api = lambda: (lambda d: {c["id"]: c for c in (d.get("people") or []) + (d.get("groups") or [])})(s.ctx.request.get(s.base + "/api/photos/people").json())

        def click(t, settle=0.8):
            x, y = s.scroll_to(t, secs=20)  # wait for the target, scroll its list until it is inside the window
            s.click_xy(x, y, settle=settle)

        held = []

        def release():  # let the held calls through (the server answers now)
            while held:
                try: held.pop(0)()
                except Exception as ex:
                    if "already handled" not in str(ex): raise

        def hold(secs, fail=None):  # POSTs wait until release() (or a merge is refused); reads pass
            def h(route):
                try:
                    if route.request.method != "POST":
                        route.continue_()
                    elif fail and route.request.url.endswith("/people/merge"):
                        held.append(lambda r=route: r.fulfill(status=500, content_type="application/json", body=json.dumps({"error": fail})))
                    else:
                        held.append(route.continue_)
                except Exception as ex:
                    if "already handled" not in str(ex): raise
            return h

        s.sign_in("bob")
        if len(api()) < 3:
            rec("seed: 3+ people (run starbase-seed-people.sh first)", False, len(api()))
            print(f"{sum(res)}/{len(res)} PASS"); sys.exit(1)
        s.open("drive", tab="photos"); time.sleep(6)
        if "person:0" not in tg():
            click("People") if "People" in tg() else click("photos:menu:view:people")
        s.wait_for(lambda: "person:0" in tg(), 30)

        def to_list():
            if "people:back" in tg(): click("people:back"); time.sleep(1.5)
            s.wait_for(lambda: "person:0" in tg() and not ins().get("pending"), 20)

        def open_unnamed(skip=0):
            to_list(); n = len(pp().get("named") or [])
            click(f"person:{n + skip}"); s.wait_for(lambda: "people:also" in tg(), 15)

        for w in [int(x) for x in os.environ.get('WIDTHS', '1280,640').split(',')]:
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            tag = f"{br}-{w}"
            s.pg.route("**/api/photos/people/**", hold(2.5))
            # N. naming
            to_list(); n = len(pp().get("named") or []); name = f"Inst{w} {int(time.time()) % 100000}"
            s.wait_for(lambda: f"people:name:{n}" in tg(), 20)
            click(f"people:name:{n}"); time.sleep(0.5)
            s.pg.keyboard.type(name); s.pg.keyboard.press("Enter"); time.sleep(0.5)
            rec(f"{tag} N: name shows before the reply", name in [c["name"] for c in cards().values()] and ins().get("pending") == 1, (ins(), len(held), [c["name"] for c in cards().values()][:5]))
            s.shot(f"{tag}-named-at-once"); release()
            s.wait_for(lambda: ins().get("pending") == 0, 15)
            gone = 0; why = []
            for k in range(15):  # watch 1.5 s: the name must never blink away when the reply lands
                names = [c["name"] for c in cards().values()]
                if name not in names:
                    gone += 1; why.append((k, len(names), len(pp().get("named") or []), len(pp().get("groups") or []), ins().get("pending"), pp().get("scan")))
                time.sleep(0.1)
            rec(f"{tag} N: name kept after the reply", gone == 0 and any(c.get("name") == name for c in api().values()), (ins(), "missing samples", gone, why, "stale reads dropped", ins().get("stale")))
            # M. merge two (the first two not-named)
            open_unnamed(0)
            c0 = {i: dict(c) for i, c in cards().items()}
            opened = pp().get("page") and next((i for i, c in c0.items() if not c["name"]), None)
            click("people:also"); s.wait_for(lambda: mg().get("open") and not mg().get("loading"), 20)
            tiles = mg().get("tiles") or []
            pick = next((i for i, t in enumerate(tiles) if not t.get("name")), None)
            rec(f"{tag} M: a not-named tile to merge", pick is not None, (len(tiles), mg().get("from"), len(cards()), s.ctx.request.get(s.base + f"/api/photos/people/{mg().get('from')}/alike").status if pick is None else ""))
            click(f"people:pick:{pick}"); n_before = len(cards())
            click("people:merge-go", settle=0.3)
            rec(f"{tag} M: one entry fewer at once, call still out", len(cards()) == n_before - 1 and ins().get("pending") == 1, (n_before, len(cards()), ins(), len(held)))
            release(); s.wait_for(lambda: ins().get("pending") == 0, 20); time.sleep(1.5)
            srv = api()
            rec(f"{tag} M: after the reply the counts equal the server", {i: c["count"] for i, c in cards().items()} == {i: c["count"] for i, c in srv.items()}, (len(cards()), len(srv)))
            s.shot(f"{tag}-merged")
            # R. remove a face
            to_list(); big = max(cards().values(), key=lambda c: c["count"]); idx = [c["id"] for c in (pp().get("named") or []) + (pp().get("groups") or [])].index(big["id"])
            click(f"person:{idx}"); p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
            click(f"tab:Faces {p.get('faces_total', 0):,}"); s.wait_for(lambda: pg().get("tab") == "faces" and pg().get("held"), 30)
            t0 = pg().get("faces_total")
            click("people:select-faces"); s.wait_for(lambda: "people:face-select:0" in tg(), 20)
            fi = 0
            click(f"people:face-select:{fi}"); click("people:remove-selected"); s.wait_for(lambda: "people:remove-yes" in tg(), 10)
            click("people:remove-yes", settle=0.3)
            rec(f"{tag} R: face gone at once", (pg().get("faces_total") or 0) == (t0 or 0) - 1, (t0, pg().get("faces_total")))
            release(); s.wait_for(lambda: ins().get("pending") == 0, 20); time.sleep(1)
            # F. a refused merge is undone
            s.pg.unroute("**/api/photos/people/**"); s.pg.route("**/api/photos/people/**", hold(0, fail="Face recognition is busy"))
            srv0 = {i: c["count"] for i, c in api().items()}
            s.wait_for(lambda: {i: c["count"] for i, c in cards().items()} == srv0, 20)  # the read after R's answer has landed
            open_unnamed(0); before = {i: c["count"] for i, c in cards().items()}
            click("people:also"); s.wait_for(lambda: mg().get("open") and not mg().get("loading"), 20)
            tiles = mg().get("tiles") or []; pick = next((i for i, t in enumerate(tiles) if not t.get("name")), None)
            click(f"people:pick:{pick}"); click("people:merge-go", settle=0.2)
            rec(f"{tag} F: shown at once", len(cards()) == len(before) - 1 or ins().get("pending") == 1, (len(before), len(cards()), ins()))
            release(); s.wait_for(lambda: ins().get("undone") and ins().get("pending") == 0, 20); time.sleep(1.5)
            rec(f"{tag} F: undone with the message", ins().get("last_failed") == "Couldn't merge: Face recognition is busy. Nothing changed." and {i: c["count"] for i, c in cards().items()} == before, (ins().get("last_failed"), "missing", sorted(set(before) - set(cards())), "counts", {i: (before[i], cards().get(i, {}).get("count")) for i in before if i not in cards() or cards()[i]["count"] != before[i]}, "pending", ins().get("pending"), len(cards()), len(before), "server before", len(srv0), "only-client", sorted(set(before) - set(srv0)), "only-server", sorted(set(srv0) - set(before)), "changed", [i for i in before if i in cards() and cards()[i]["count"] != before[i]]))
            s.shot(f"{tag}-refused")
            # G. a temporary refusal offers Retry; the retry (server fine now) goes through
            rec(f"{tag} G: Retry offered after a server error", "people:retry" in tg(), sorted(tg())[:20])
            s.pg.unroute("**/api/photos/people/**")
            n0 = len(cards()); click("people:retry", settle=0.3)
            s.wait_for(lambda: ins().get("pending") == 0 and len(cards()) < n0, 20); time.sleep(1.5)
            rec(f"{tag} G: retry merged it and Retry is gone", len(cards()) < n0 and "people:retry" not in tg() and {i: c["count"] for i, c in cards().items()} == {i: c["count"] for i, c in api().items()}, (n0, len(cards()), len(api())))
            # reload = server state
            s.pg.reload(); time.sleep(6)
            if "people:back" in tg(): click("people:back"); time.sleep(1.5)
            if "person:0" not in tg():
                if "photos:menu:view:people" not in tg() and "photos:menu" in tg(): click("photos:menu"); time.sleep(1)  # narrow window: the pages sit in the Menu drawer
                click("People") if "People" in tg() else click("photos:menu:view:people")
            s.wait_for(lambda: "person:0" in tg(), 30)
            if "photos:menu:view:people" in tg():  # narrow window: the Menu drawer stays open over the list; a click beside it only closes it
                s.pg.keyboard.press("Escape"); s.wait_for(lambda: "photos:menu:view:people" not in tg(), 10)
            s.wait_for(lambda: {i: c["count"] for i, c in cards().items()} == {i: c["count"] for i, c in api().items()}, 20)
            rec(f"{tag} reload matches the server", {i: c["count"] for i, c in cards().items()} == {i: c["count"] for i, c in api().items()}, (len(cards()), len(api())))
            # smoke: wheel, click into a card
            r = tg().get("person:0")
            if r: s.pg.mouse.move(r[0], r[1]); s.pg.mouse.wheel(0, 300)
            s.wait_for(lambda: "person:0" in tg() and "photos:menu:view:people" not in tg(), 10)
            click("person:0"); rec(f"{tag} smoke: a card opens", s.wait_for(lambda: "people:back" in tg(), 10), ("person:0 at", tg().get("person:0"), "drawer open", "photos:menu:view:people" in tg(), "open", (pp().get("page") or {}).get("tab")))
            click("people:back"); time.sleep(1)
    print(f"{sum(res)}/{len(res)} PASS", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
