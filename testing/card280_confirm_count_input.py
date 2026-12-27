#!/usr/bin/env python3
"""Real-input check of card 280: after confirming the faces to check, the "N to check" count goes at once and opening
a "to check" view never freezes, even when the server has none left.
Usage: card280_confirm_count_input.py URL [--browser chromium|firefox]   (no --remote; runs through ship_and_run)
Seed first (as bob): starbase-seed-people.sh URL (FEATURES=ml server). Per width 1280, 960 (dark), on the first person
with faces to check (named "Sally Ride" if unnamed):
 A. selection path (live 6 Dec): click people:to-check, people:face-select:0, people:select-more > people:select-shown, people:confirm-selected
    -> page to_check 0 and people:to-check gone within 2 s; reload the page: still 0; Undo (message-bar:action) brings it back.
 B. the same after a reload: still gone; the old "Confirm all" call is refused and confirms nothing (card 651).
 C. stale count (the freeze): the faces are confirmed on the server behind the page's back, then people:to-check is
    clicked -> the view ends with 0 to check within 5 s and the page still answers (restarts stay small).
 Smoke: wheel-scroll the faces grid (offset grows), click a face (viewer opens), Escape, type in the search box.
Shots <browser>-<w>-*.png."""
import json, os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))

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
        pg = lambda: pp().get("page") or {}

        def click(t, settle=0.8):
            r = tg().get(t)
            if not r:
                raise AssertionError(f"no target {t}; have {sorted(tg())[:40]}")
            s.click_xy(r[0], r[1], settle=settle)  # targets are [centre x, centre y]


        low = []

        def mark(face):
            # Every fix is put down on the server under a number that only goes up: hide one face and undo it to learn the newest.
            n = s.ctx.request.post(s.base + "/api/photos/people/faces/ignore", data=json.dumps({"faces": [face]}), headers={"content-type": "application/json"}).json()["record"]
            s.ctx.request.post(s.base + f"/api/photos/people/merges/{n}/undo", data="{}", headers={"content-type": "application/json"})
            return n

        def put_back(face):
            """Undoes every fix since the last call, newest first (card 666: Undo goes by its record)."""
            n = mark(face)
            for k in range(n - 1, low[0] if low else n - 1, -1):
                s.ctx.request.post(s.base + f"/api/photos/people/merges/{k}/undo", data="{}", headers={"content-type": "application/json"})
            low[:] = [n]

        s.sign_in("bob")
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        who = None
        gs = sorted((lst.get("people") or []) + (lst.get("groups") or []), key=lambda c: -c.get("count", 0))
        if len(gs) > 2 and not any((s.ctx.request.get(s.base + f"/api/photos/people/{c['id']}").json().get("to_check") or 0) > 0 for c in gs[:3]):
            # the seed makes small, clean groups: merge every other one into the biggest so it holds far-from-sure faces
            s.ctx.request.post(s.base + "/api/photos/people/merge", data=json.dumps({"ids": [c["id"] for c in gs[1:]], "into": gs[0]["id"]}),
                               headers={"content-type": "application/json"})
            lst = s.ctx.request.get(s.base + "/api/photos/people").json()
            gs = sorted((lst.get("people") or []) + (lst.get("groups") or []), key=lambda c: -c.get("count", 0))
        for p in gs:
            r = s.ctx.request.get(s.base + f"/api/photos/people/{p['id']}")
            if r.ok and (r.json().get("to_check") or 0) > 0:
                if not p.get("name"):  # the seed leaves people unnamed: name one (as the owner would)
                    nm = s.ctx.request.post(s.base + f"/api/photos/people/{p['id']}/name", data=json.dumps({"name": "Sally Ride"}),
                                            headers={"content-type": "application/json"})
                    if not nm.ok:
                        continue
                    p["name"] = "Sally Ride"
                who = p["name"]; who_id = p["id"]
                break
        if who:  # from here on every fix is put back again
            put_back(s.ctx.request.get(s.base + f"/api/photos/people/{who_id}/faces?limit=500").json()["faces"][0]["face"])
        if not rec("seed: a named person with faces to check", who, [p.get("name") for p in lst.get("people") or []]):
            sys.exit(1)

        J = {"content-type": "application/json"}
        api = lambda path: s.ctx.request.get(s.base + path).json()
        post = lambda path, b: s.ctx.request.post(s.base + path, data=json.dumps(b), headers=J)
        n0 = api(f"/api/photos/people/{who_id}").get("to_check") or 0
        rec("seed: at least 10 faces to check", n0 >= 10, n0)
        s.open("drive", tab="photos")
        time.sleep(6)

        def reset():
            fl = api(f"/api/photos/people/{who_id}/faces?limit=500").get("faces") or []
            put_back(fl[0]["face"])
            return api(f"/api/photos/people/{who_id}")

        def open_person():
            if "people:back" in tg():
                click("people:back")
                time.sleep(1.5)
            if "person:0" not in tg():
                click("People")
                s.wait_for(lambda: "person:0" in tg(), 30)
            s.wait_for(lambda: any(c["name"] == who for c in pp().get("named") or []), 40)
            i = next(k for k, c in enumerate(pp().get("named") or []) if c["name"] == who)
            want = api(f"/api/photos/people/{who_id}")
            click(f"person:{i}")
            return s.wait_for(lambda: pg().get("to_check") == want.get("to_check") and pg().get("faces_total") == want.get("faces_total") and pg(), 30) or {}

        def gone(limit):
            t0 = time.time()
            q = s.wait_for(lambda: pg().get("to_check") == 0 and "people:to-check" not in tg() and pg(), limit) or {}
            return q, round(time.time() - t0, 2)

        for w in (1280, 960):
            s.pg.set_viewport_size({"width": w, "height": 800})
            time.sleep(1.5)
            if w != 1280:
                s.pg.reload()  # the page left by the 1280 smoke run is on a person/search state: start the width fresh
                time.sleep(6)
            tag = f"{br}-{w}"
            try:
                # A. select all shown in the to-check view, Yes this is
                want = reset()
                p = open_person()
                rec(f"{tag}: A page shows the server's count", p.get("to_check") == want.get("to_check") and p.get("to_check", 0) >= 10, p.get("to_check"))
                click("people:to-check")
                s.wait_for(lambda: pg().get("check") and pg().get("held"), 15)
                click("people:face-select:0")
                click("people:select-more")
                s.wait_for(lambda: "people:select-shown" in tg(), 5)
                click("people:select-shown")
                sel = len(pp().get("selected") or [])
                rec(f"{tag}: A every face to check selected", sel == want.get("to_check"), (sel, want.get("to_check")))
                click("people:confirm-selected", settle=0.1)
                q, t = gone(2.0)
                s.shot(f"{tag}-A-confirmed")
                rec(f"{tag}: A count gone within 2 s", q.get("to_check") == 0 and not q.get("check"), (t, pg()))
                srv = api(f"/api/photos/people/{who_id}").get("to_check")
                rec(f"{tag}: A server agrees", srv == 0, srv)
                click("message-bar:action")
                q = s.wait_for(lambda: (pg().get("to_check") or 0) > 0 and pg(), 15) or {}
                rec(f"{tag}: A Undo brings them back", q.get("to_check") == want.get("to_check") and "people:to-check" in tg(), q.get("to_check"))
                # B. "Confirm all" is gone; confirmed again by hand, then reload: still gone
                r = post(f"/api/photos/people/{who_id}/confirm", {"all": True})
                rec(f"{tag}: B the old Confirm all is refused", r.status == 400 and api(f"/api/photos/people/{who_id}").get("to_check") == want.get("to_check"), (r.status, r.text()[:200]))
                click("people:to-check")
                s.wait_for(lambda: pg().get("check") and pg().get("held") and "people:face-select:0" in tg(), 15)
                click("people:face-select:0")
                click("people:select-more")
                s.wait_for(lambda: "people:select-shown" in tg(), 5)
                click("people:select-shown")
                click("people:confirm-selected", settle=0.1)
                q, t = gone(2.0)
                rec(f"{tag}: B count gone within 2 s", q.get("to_check") == 0, (t, pg()))
                s.wait_for(lambda: api(f"/api/photos/people/{who_id}").get("to_check") == 0, 10)  # the confirm reached the server (a reload would cancel it in flight)
                s.pg.reload()
                time.sleep(6)
                q = open_person()
                rec(f"{tag}: B after reload still gone", q.get("to_check") == 0 and "people:to-check" not in tg(), q.get("to_check"))
                click("message-bar:action") if "message-bar:action" in tg() else None
                # C. the live freeze: the count on screen is stale, the server has none left
                want = reset()
                q = open_person()
                rec(f"{tag}: C page shows faces to check", (q.get("to_check") or 0) > 0, q.get("to_check"))
                left = api(f"/api/photos/people/{who_id}/faces?check=1&limit=500").get("faces") or []
                post(f"/api/photos/people/{who_id}/confirm", {"faces": [x["face"] for x in left]})
                click("people:to-check", settle=0.1)
                q, t = gone(5.0)
                s.shot(f"{tag}-C-stale")
                rec(f"{tag}: C stale count ends the view, no freeze", q.get("to_check") == 0 and not q.get("check") and (q.get("restarts") or 0) <= 3, (t, pg()))
                # smoke: the page still answers real input
                reset()
                q = open_person()
                click("tab:Faces " + f"{q.get('faces_total', 0):,}")
                s.wait_for(lambda: pg().get("held"), 15)
                g = tg().get("people:faces-grid")
                s.pg.mouse.move(g[0], g[1])
                for _ in range(4):
                    s.pg.mouse.wheel(0, 300)
                    time.sleep(0.3)
                time.sleep(0.8)
                if (pg().get("faces_total") or 0) > 30:
                    rec(f"{tag}: smoke wheel scrolled the grid", (pg().get("offset") or 0) > 0, pg().get("offset"))
                f1 = next((k for k in tg() if k.startswith("face:")), None)
                if rec(f"{tag}: smoke a face to click", f1):
                    click(f1)
                    rec(f"{tag}: smoke the face opens its picture", s.wait_for(lambda: s.snapshot("home.photos.viewer"), 15))
                    s.key("Escape")
                    time.sleep(1)
                box = next((k for k in tg() if "search" in k), None)
                if rec(f"{tag}: smoke a search box", box, sorted(tg())[:30]):
                    click(box)
                    s.pg.keyboard.type("Sally")
                    time.sleep(1)
                    rec(f"{tag}: smoke typing lands", "Sally" in json.dumps(s.snapshot("home.photos") or {}), "")
                    s.key("Escape")
            except Exception as e:
                rec(f"{tag}: ran", False, repr(e))
                s.shot(f"{tag}-error")
    print("ALL PASS" if res and all(res) else f"FAIL {res.count(False)} of {len(res)}", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/f280")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/f280-{os.getpid()}", pyname="p.py", shots_to=d))
