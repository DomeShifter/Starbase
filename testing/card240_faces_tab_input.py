#!/usr/bin/env python3
"""Real-input check of card 240 slice 2: a person's page has "Photos N | Faces N" tabs, Photos first; Faces is a
virtual grid (pages of 200) with a sort, a count line, "Jump to…" past 200 faces and pinned tabs + toolbar.
Usage: card240_faces_tab_input.py URL [--browser chromium|firefox]   (runs on CT105 through ship_and_run)
Seed first (as bob), e.g. 300 varied pictures of one face + 3 of another:
    card182_people_merge_api_check.py URL --user bob --password bobspassword --pics DIR --owner ada --owner-password adapassword
This script names (API) the biggest group "Many240" and a group of exactly 3 faces "Three240" when nobody has those names.
Per width 1280, 960 (dark): Drive > Photos > People; open each person: the page opens on Photos; the tab strip is drawn;
click "Faces N": every face count/held/sort checked; the count line; Three240 shows the few-faces note; Many240 shows
"Jump to…"; Sort > Newest re-asks; wheel-scroll the grid (faces move, tabs + toolbar do not); click a face -> the
viewer opens; Escape; type into the title. Shots <browser>-<w>-<who>-{photos,faces,scrolled}.png. Exit 1 on any FAIL."""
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

        def click(t, button=1):
            r = tg().get(t)
            if not r:
                raise AssertionError(f"no target {t}; have {sorted(tg())[:40]}")
            s.click_xy(r[0], r[1], button=button)
            time.sleep(0.8)  # targets are [centre x, centre y]

        s.sign_in("bob")
        J = {"content-type": "application/json"}
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        have = {p.get("name") for p in lst.get("people") or []}
        groups = sorted(lst.get("groups") or [], key=lambda g: -(g.get("count") or 0))
        def faces_of(g):  # the list count is pictures (2 per face in the seed), so ask the person for its faces
            if (g.get("count") or 0) > 12:
                return None
            r = s.ctx.request.get(s.base + f"/api/photos/people/{g['id']}")
            return r.json().get("faces_total") if r.ok else None

        for name, pick in (("Many240", lambda g: True), ("Three240", lambda g: faces_of(g) == 3)):
            if name in have:
                continue
            g = next((g for g in groups if pick(g)), None)
            rec(f"seed: a group for {name}", g, [(g.get("count")) for g in groups][:8])
            if g:
                s.ctx.request.post(s.base + f"/api/photos/people/{g['id']}/name", data=json.dumps({"name": name}), headers=J)
                groups.remove(g)
        s.open("drive", tab="photos")
        time.sleep(6)
        for w in (1280, 960):
            s.pg.set_viewport_size({"width": w, "height": 800})
            time.sleep(1.5)
            if "people:back" in tg():  # the last person page of the wider run is still open: start every width from the People list
                click("people:back")
                time.sleep(1.5)
            for who in ("Three240", "Many240"):
                tag = f"{br}-{w}-{who}"
                try:
                    if "people:back" in tg():
                        click("people:back")
                        time.sleep(1.5)
                    if "person:0" not in tg():
                        click("People")  # the sidebar entry (the People state may be loaded while another view shows)
                        s.wait_for(lambda: "person:0" in tg(), 30)
                    s.wait_for(lambda: any(c["name"] == who for c in pp().get("named") or []), 40)
                    named = pp().get("named") or []
                    i = next((k for k, c in enumerate(named) if c["name"] == who), None)
                    if not rec(f"{tag}: listed", i is not None, [c["name"] for c in named]):
                        continue
                    click(f"person:{i}")
                    p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
                    rec(f"{tag}: opens on Photos", p.get("tab") == "photos", p)
                    rec(f"{tag}: tab strip", "people:tabs" in tg() and f"tab:Photos {p.get('photos_total')}" in tg(), sorted(k for k in tg() if k.startswith("tab:")))
                    s.shot(f"{tag}-photos")
                    ft = p.get("faces_total") or 0
                    label = f"tab:Faces {ft:,}"
                    click(label)
                    p = s.wait_for(lambda: pg().get("tab") == "faces" and pg().get("held") and pg(), 30) or {}
                    rec(f"{tag}: Faces tab loads", p.get("held"), p)
                    rec(f"{tag}: first page held", p.get("held") == min(p.get("total") or -1, 200) and p.get("total") == ft, p)
                    rec(f"{tag}: least sure first", p.get("sort") == "sure", p.get("sort"))
                    rec(f"{tag}: count line", "people:faces-count" in tg())
                    if ft <= 3:
                        rec(f"{tag}: few-faces note", "people:faces-note" in tg())
                    if ft > 200:
                        rec(f"{tag}: Jump to shown", "people:faces-jump" in tg())
                        rec(f"{tag}: virtual (draws a screen or two, not all)", 0 < (p.get("faces_drawn") or 0) < ft, p.get("faces_drawn"))
                    s.shot(f"{tag}-faces")
                    # Sort: Newest asks again.
                    click("people:faces-sort")
                    s.wait_for(lambda: "Newest" in tg(), 5)
                    click("Newest")
                    p = s.wait_for(lambda: pg().get("sort") == "new" and pg().get("held") and pg(), 30) or {}
                    rec(f"{tag}: Newest re-asks", p.get("held"), pg())
                    # Smoke: wheel-scroll the grid: the faces move, the tabs and toolbar stay.
                    t0, b0 = tg().get("people:tabs"), tg().get("people:faces-sort")
                    g = tg().get("people:faces-grid")
                    s.pg.mouse.move(g[0], g[1])
                    for _ in range(4):
                        s.pg.mouse.wheel(0, 300)
                        time.sleep(0.3)
                    time.sleep(0.8)
                    if ft > 30:
                        rec(f"{tag}: wheel scrolled the grid", (pg().get("offset") or 0) > 0, pg().get("offset"))
                    rec(f"{tag}: tabs + toolbar pinned", tg().get("people:tabs") == t0 and tg().get("people:faces-sort") == b0, (t0, tg().get("people:tabs")))
                    s.shot(f"{tag}-scrolled")
                    f0 = next((k for k in tg() if k.startswith("face:")), None)
                    if rec(f"{tag}: a face on screen", f0):
                        click(f0)
                        rec(f"{tag}: a face opens its picture", s.wait_for(lambda: s.snapshot("home.photos.viewer"), 15))
                        s.key("Escape")
                        time.sleep(1)
                    # Type: the title still takes typing (Escape cancels the rename).
                    click("people:title")
                    s.pg.keyboard.type("x", delay=40)
                    time.sleep(0.5)
                    rec(f"{tag}: typed into the title", pp().get("editing") is not None, pp().get("editing"))
                    s.key("Escape")
                except Exception as e:  # one person failing must not hide the others
                    rec(f"{tag}: ran", False, repr(e))
                    s.shot(f"{tag}-error")
    print("ALL PASS" if res and all(res) else f"FAIL {res.count(False)} of {len(res)}", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/p240b")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/p240b-{os.getpid()}", pyname="p.py", shots_to=d))
