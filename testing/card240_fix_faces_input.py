#!/usr/bin/env python3
"""Real-input check of card 240 slice 3: fixing faces on a person's page (Faces and Photos tabs).
Usage: card240_fix_faces_input.py URL [--browser chromium|firefox] [--widths 1280,960]   (runs on CT105 via ship_and_run)
Seed first (as bob), the same way as slice 2 (card240_faces_tab_input.py): ~76+ pictures of one face, e.g.
    card182_people_merge_api_check.py URL --user bob --password bobspassword --pics DIR --owner ada --owner-password adapassword
The biggest group is named "Fix240" by API when nobody has that name. Per width (dark; Photos is always dark):
open Fix240 > Faces: Select; tick 3 faces; shift-click a 7th (range); Cancel; tick 2 > Hide > Undo (count back);
tick 1 > Not a face (count -1); tick 2 > "Not Fix240…" > empty name > Remove (count -2, faces go to Not named yet);
tick 2 > "Not Fix240…" > type a name > Remove (count -2, that person now exists); right-click a face >
Use as profile picture (the person's cover changes); Photos tab: select 1 picture > "Fix240 isn't in these…" > Remove
(pictures -1); ⋮ has no Check faces any more (card 651). Smoke: wheel-scroll the grid, type into the title.
Shots <browser>-<w>-{select,dialog,cover,photos-bar,check}.png. Exit 1 on any FAIL."""
import json, os, subprocess, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
WHO = "Fix240"


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    widths = [int(w) for w in (a[a.index("--widths") + 1] if "--widths" in a else "1280,960").split(",")]
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
        return ok

    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        pg = lambda: pp().get("page") or {}
        sel = lambda: pp().get("selected") or []
        J = {"content-type": "application/json"}

        def click(t, button=1, shift=False):
            r = tg().get(t)
            if not r:
                raise AssertionError(f"no target {t}; have {sorted(tg())[:40]}")
            if shift:
                subprocess.run(["xdotool", "keydown", "shift"])
            s.click_xy(r[0], r[1], button=button)
            if shift:
                subprocess.run(["xdotool", "keyup", "shift"])
            time.sleep(0.8)  # targets are [centre x, centre y]

        def api(path):
            r = s.ctx.request.get(s.base + path)
            return r.json() if r.ok else {}

        def people():
            return api("/api/photos/people")

        def person_id():
            return next((p["id"] for p in people().get("people") or [] if p.get("name") == WHO), None)

        def faces_total():
            pid = person_id()
            return api(f"/api/photos/people/{pid}").get("faces_total") if pid else None

        def cmd(target, **kw):
            return s.pg.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(target)},{json.dumps(kw)}))")


        low, low_face = [], []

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

        def big_person():
            if low:  # what the width before took off comes back
                put_back(low_face[0])
            # The seed's groups are small: all of them joined make one big person (again after a run in another browser took faces off).
            lst = people()
            all_ = sorted((lst.get("people") or []) + (lst.get("groups") or []), key=lambda g: -(g.get("count") or 0))
            big = person_id() or (all_ and all_[0]["id"])
            rest = [g["id"] for g in all_ if g["id"] != big]
            if (faces_total() or 0) < 18 and rest:
                r = s.ctx.request.post(s.base + "/api/photos/people/merge", data=json.dumps({"ids": rest, "into": big}), headers=J)
                big = r.json().get("person") or big if r.ok else big
            if person_id() is None and big:
                s.ctx.request.post(s.base + f"/api/photos/people/{big}/name", data=json.dumps({"name": WHO}), headers=J)
            low_face[:] = [api(f"/api/photos/people/{person_id()}/faces?limit=1")["faces"][0]["face"]]
            low[:] = [mark(low_face[0])]
            rec("seed: a person with many faces", (faces_total() or 0) >= 18, (faces_total(), [g.get("count") for g in all_]))

        def open_faces():
            if "people:back" in tg():
                click("people:back")
                time.sleep(1.5)
            if "person:0" not in tg():
                click("People")
                s.wait_for(lambda: "person:0" in tg(), 30)
            s.wait_for(lambda: any(c["name"] == WHO for c in pp().get("named") or []), 40)
            i = next(k for k, c in enumerate(pp().get("named") or []) if c["name"] == WHO)
            click(f"person:{i}")
            p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
            click(f"tab:Faces {p.get('faces_total', 0):,}")
            s.wait_for(lambda: pg().get("tab") == "faces" and pg().get("held"), 30)

        def tick(*idx, shift_last=False):
            if "people:face-select:0" not in tg():
                click("people:select-faces")
            for k, i in enumerate(idx):
                click(f"people:face-select:{i}", shift=shift_last and k == len(idx) - 1)

        def total_changes(before, want, tag):
            got = s.wait_for(lambda: (lambda t: t if t is not None and t != before else None)(faces_total()), 30)
            return rec(tag, got is not None and before - got == want, (before, got))

        for w in widths:
            s.pg.set_viewport_size({"width": w, "height": 520})  # (low, so that some twenty faces scroll)
            time.sleep(1.5)
            tag = f"{br}-{w}"
            big_person()
            s.open("drive", tab="photos")  # afresh: the Undo message of the width before covers faces in a low window
            time.sleep(6)
            try:
                open_faces()
                n0 = faces_total() or 0
                rec(f"{tag}: Fix240 has faces to fix", n0 >= 12, n0)
                # Tick 3, then shift-click the 7th: a range from the last tick.
                tick(0, 1, 2)
                rec(f"{tag}: 3 ticked", len(sel()) == 3, sel())
                rec(f"{tag}: selection bar", "people:faces-bar" in tg() and "people:remove-selected" in tg())
                click("people:face-select:6", shift=True)
                rec(f"{tag}: shift-click selects the range", len(sel()) == 7, sel())
                s.shot(f"{tag}-select")
                # Smoke: wheel-scroll keeps the selection.
                g = tg().get("people:faces-grid")
                s.pg.mouse.move(g[0], g[1])
                for _ in range(3):
                    s.pg.mouse.wheel(0, 300)
                    time.sleep(0.3)
                time.sleep(0.8)
                rec(f"{tag}: wheel scrolled, selection kept", (pg().get("offset") or 0) > 0 and len(sel()) == 7, (pg().get("offset"), len(sel())))
                for _ in range(3):
                    s.pg.mouse.wheel(0, -300)
                    time.sleep(0.3)
                time.sleep(0.8)
                click("people:select-cancel")
                rec(f"{tag}: Cancel clears", not sel(), sel())
                # Hide 2, then Undo.
                tick(0, 1)
                click("people:select-more")
                s.wait_for(lambda: "people:hide-selected" in tg(), 5)
                click("people:hide-selected")
                rec(f"{tag}: Undo bar", s.wait_for(lambda: "message-bar:action" in tg(), 10), pp().get("fix"))
                total_changes(n0, 2, f"{tag}: Hide takes 2 faces off")
                click("message-bar:action")
                back = s.wait_for(lambda: faces_total() == n0, 30)
                rec(f"{tag}: Undo gives them back", back, faces_total())
                # Not a face (1).
                n1 = faces_total()
                tick(0)
                click("people:select-more")
                s.wait_for(lambda: "people:notface-selected" in tg(), 5)
                click("people:notface-selected")
                total_changes(n1, 1, f"{tag}: Not a face takes 1 off")
                # Not Fix240… with the name box empty: to Not named yet.
                n2 = faces_total()
                tick(0, 1)
                click("people:remove-selected")
                rec(f"{tag}: remove dialog", s.wait_for(lambda: "people:remove-yes" in tg(), 10) and "people:remove-name" in tg())
                s.shot(f"{tag}-dialog")
                click("people:remove-yes")
                total_changes(n2, 2, f"{tag}: Not {WHO} (no name) takes 2 off")
                # Not Fix240… with a name: a new person with those faces.
                other = f"Other240 {br} {w} {os.getpid()}"
                n3 = faces_total()
                tick(0, 1)
                click("people:remove-selected")
                s.wait_for(lambda: "people:remove-name" in tg(), 10)
                click("people:remove-name")
                s.pg.keyboard.type(other, delay=20)
                time.sleep(0.5)
                click("people:remove-yes")
                total_changes(n3, 2, f"{tag}: Not {WHO} (named) takes 2 off")
                op = s.wait_for(lambda: next((p for p in people().get("people") or [] if p.get("name") == other), None), 20)
                rec(f"{tag}: the named faces land in '{other}'", op, op)
                # Use as profile picture (right-click menu).
                pid = person_id()
                c0 = api(f"/api/photos/people/{pid}").get("cover")
                cands = sorted((k for k in dict(tg()) if k.startswith("face:")), key=lambda k: int(k[5:]))[2:5] or ["face:0"]
                c1 = None
                for f in cands:
                    click(f, button=3)
                    rec(f"{tag}: right-click menu", s.wait_for(lambda: "people:ctx-cover" in tg(), 5) and "people:ctx-notface" in tg())
                    s.shot(f"{tag}-menu")
                    click("people:ctx-cover")
                    c1 = s.wait_for(lambda: (lambda c: c if c != c0 else None)(api(f"/api/photos/people/{pid}").get("cover")), 8)
                    if c1:
                        break
                rec(f"{tag}: profile picture changed", c1, (c0, c1))
                s.shot(f"{tag}-cover")
                # Photos tab: select 1 picture > "Fix240 isn't in these…".
                p = pg()
                click(f"tab:Photos {p.get('photos_total', 0):,}")
                s.wait_for(lambda: "photos:tile:0" in tg(), 30)
                ph0 = pg().get("photos_total") or 0
                cmd("home:photos:select", indexes=[0])
                s.wait_for(lambda: "photos:sel:more" in tg(), 10)
                click("photos:sel:more")  # card 607: the row is under More in the shared bar
                rec(f"{tag}: photos bar", s.wait_for(lambda: "people:photos-not" in tg(), 10))
                s.shot(f"{tag}-photos-bar")
                click("people:photos-not")
                s.wait_for(lambda: "people:remove-yes" in tg(), 10)
                click("people:remove-yes")
                ph1 = s.wait_for(lambda: (lambda t: t if t and t < ph0 else None)(api(f"/api/photos/people/{pid}").get("photos_total")), 30)
                rec(f"{tag}: a picture left {WHO}", ph1, (ph0, ph1))
                # Card 651: ⋮ keeps Rename and Hide; "N to check" is the one way to the faces to check.
                click("people:more")
                rec(f"{tag}: the page's menu", s.wait_for(lambda: "people:menu-hide" in tg(), 5) and "people:menu-rename" in tg() and "people:menu-not" not in tg(), sorted(k for k in tg() if "menu-" in k))
                s.shot(f"{tag}-page-menu")
                s.key("Escape")
                s.wait_for(lambda: "people:menu-hide" not in tg(), 5)
                # Smoke: type into the title (Escape cancels).
                click("people:title")
                s.pg.keyboard.type("x", delay=40)
                time.sleep(0.5)
                rec(f"{tag}: typed into the title", pp().get("editing") is not None, pp().get("editing"))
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
        d = os.path.expanduser("~/.cache/starbase-shots/p240c")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/p240c-{os.getpid()}", pyname="p.py", shots_to=d))
