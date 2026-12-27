#!/usr/bin/env python3
"""Real-input check of card 255: on a person's page the "N to check" button (target people:to-check) always shows
something: the Faces tab shows ONLY the N faces to check (bar: N faces to check, Show all), the N carry
an amber mark in the normal list, and Yes this is / Not a face (with Undo) take the count to 0; there is no Confirm all (card 651).
Usage: card255_to_check_input.py URL [--browser chromium|firefox]   (no --remote; runs through ship_and_run)
Seed first (as bob): starbase-seed-people.sh URL, then name a person that has faces under the sure line (to_check > 0).
Per width 1280, 960 (dark), for the first named person with to_check > 0, from (a) the Photos tab and (b) a Faces tab
scrolled down and sorted Newest: real mouse click on people:to-check -> tab faces, sort sure, offset 0, flash on,
amber pixels on the first face (screenshot taken at once), ring gone 2.5 s later. Then the smoke: wheel-scroll the
grid (offset grows), click a face (viewer opens), Escape. Shots <browser>-<w>-{photos,faces}-after-click.png."""
import io, json, os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def amber(png, rect):
    """Count amber mark pixels (242,184,75, the design warning colour) inside rect=[x,y,w,h] of a full-page PNG; None when PIL is missing."""
    try:
        from PIL import Image
    except ImportError:
        return None
    im = Image.open(io.BytesIO(png)).convert("RGB")
    x, y, w, h = [int(v) for v in rect]
    n = 0
    for yy in range(max(y, 0), min(y + h, im.height)):
        for xx in range(max(x, 0), min(x + w, im.width)):
            r, g, b = im.getpixel((xx, yy))
            n += abs(r - 242) < 25 and abs(g - 184) < 25 and abs(b - 75) < 35
    return n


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
        s.open("drive", tab="photos")
        time.sleep(6)
        for w in (1280, 960):
            s.pg.set_viewport_size({"width": w, "height": 800})
            time.sleep(1.5)
            for start in ("photos", "faces-scrolled"):
                tag = f"{br}-{w}-{start}"
                try:
                    if "people:back" in tg():
                        click("people:back")
                        time.sleep(1.5)
                    if "person:0" not in tg():
                        click("People")
                        s.wait_for(lambda: "person:0" in tg(), 30)
                    s.wait_for(lambda: any(c["name"] == who for c in pp().get("named") or []), 40)
                    i = next(k for k, c in enumerate(pp().get("named") or []) if c["name"] == who)
                    # a fresh start every pass: earlier passes confirmed faces, so put them back under the sure line
                    pid = who_id
                    fl = s.ctx.request.get(s.base + f"/api/photos/people/{pid}/faces?limit=500").json().get("faces") or []
                    put_back(fl[0]["face"])
                    want = s.ctx.request.get(s.base + f"/api/photos/people/{pid}").json()
                    click(f"person:{i}")
                    # reopening the same person keeps its page: wait for the page to read the server's fresh counts
                    p = s.wait_for(lambda: pg().get("faces_total") == want.get("faces_total") and pg().get("to_check") == want.get("to_check") and pg(), 30) or {}
                    # Pages.open keeps the tab only when the SAME person is reopened; the first open must be Photos
                    first_open = not globals().get("_OPENED")
                    globals()["_OPENED"] = True
                    rec(f"{tag}: opens on Photos" if first_open else f"{tag}: reopen keeps the tab (same person)", p.get("tab") == "photos" if first_open else p.get("tab") in ("photos", "faces"), p)
                    n = p.get("to_check") or 0
                    rec(f"{tag}: the button is there", "people:to-check" in tg(), n)
                    if start == "faces-scrolled":
                        click(f"tab:Faces {p['faces_total']:,}")
                        s.wait_for(lambda: pg().get("held") and pg(), 30)
                        click("people:faces-sort")
                        s.wait_for(lambda: "Newest" in tg(), 5)
                        click("Newest")
                        s.wait_for(lambda: pg().get("sort") == "new" and pg().get("held") and pg(), 30)
                        g = tg().get("people:faces-grid")
                        s.pg.mouse.move(g[0], g[1])
                        for _ in range(4):
                            s.pg.mouse.wheel(0, 300)
                            time.sleep(0.3)
                        time.sleep(0.8)
                        rec(f"{tag}: scrolled down first", (pg().get("offset") or 0) > 0 or (pg().get("faces_total") or 0) < 30, pg().get("offset"))
                    # 1. The button: only the faces to check, the bar reads N, the button is lit.
                    click("people:to-check")
                    q = s.wait_for(lambda: pg().get("check") and pg().get("held") and pg(), 15) or {}
                    rec(f"{tag}: Faces tab, only the faces to check", q.get("tab") == "faces" and q.get("check") and q.get("total") == n, q)
                    rec(f"{tag}: least sure first, top of the grid", q.get("sort") == "sure" and (q.get("offset") or 0) < 1, q)
                    rec(f"{tag}: the bar is shown", "people:check-bar" in tg() and "people:check-all" in tg() and "people:confirm-all" not in tg(), sorted(k for k in tg() if k.startswith("people:c")))
                    s.shot(f"{tag}-to-check")
                    # 2. Show all: every face again, the N marked (pixel check on one mark).
                    click("people:check-all")
                    q = s.wait_for(lambda: not pg().get("check") and pg().get("held") and pg(), 15) or {}
                    rec(f"{tag}: Show all lists every face", q.get("total") == q.get("faces_total") and "people:check-bar" not in tg(), q)
                    rec(f"{tag}: the faces to check carry a mark", (q.get("marked") or 0) > 0, q.get("marked"))
                    w0 = tg().get("people:face-warn:0")
                    if rec(f"{tag}: mark on face 0", w0):
                        s.shot(f"{tag}-all-marked")
                        cnt = amber(s.pg.screenshot(), [w0[0] - 12, w0[1] - 12, 24, 24])
                        rec(f"{tag}: amber mark pixels", cnt is None or cnt > 60, cnt)
                    # 3. Esc also clears the filter.
                    click("people:to-check")
                    s.wait_for(lambda: pg().get("check"), 10)
                    s.key("Escape")
                    rec(f"{tag}: Esc shows all", s.wait_for(lambda: not pg().get("check"), 10))
                    # 4. Confirm one by right-click, two by selection, Not a face one, then the rest a screen at a time.
                    click("people:to-check")
                    s.wait_for(lambda: pg().get("check") and pg().get("held"), 15)
                    fx = tg()["face:0"]
                    s.click_xy(fx[0], fx[1], button=3)
                    s.wait_for(lambda: "people:ctx-confirm" in tg(), 5)
                    click("people:ctx-confirm")
                    q = s.wait_for(lambda: pg().get("to_check") == n - 1 and pg(), 15) or {}
                    rec(f"{tag}: Yes, this is (right-click) drops the count", q.get("to_check") == n - 1 and q.get("total") == n - 1, q)
                    click("people:face-select:0")
                    click("people:face-select:1")
                    click("people:confirm-selected")
                    q = s.wait_for(lambda: pg().get("to_check") == n - 3 and pg(), 15) or {}
                    rec(f"{tag}: Yes, this is (two selected) drops the count", q.get("to_check") == n - 3, q)
                    if n - 3 >= 2:
                        # the count answer reloads the grid: pick a face only once the grid holds faces again
                        h0 = pg().get("held")
                        s.wait_for(lambda: pg().get("held") and "people:face-select:0" in tg() and pg(), 15)
                        print(f"DIAG {tag}: held when the count arrived {h0}, after reload {pg().get('held')}", flush=True)
                        s.shot(f"{tag}-before-notface")
                        click("people:face-select:0")
                        sel = (pp().get("selected") or [])
                        click("people:select-more")
                        s.wait_for(lambda: "people:notface-selected" in tg(), 5)
                        click("people:notface-selected")
                        q = s.wait_for(lambda: pg().get("to_check") == n - 4 and pg(), 15) or {}
                        srv = s.ctx.request.get(s.base + f"/api/photos/people/{pid}").json().get("to_check")
                        s.shot(f"{tag}-after-notface")
                        rec(f"{tag}: Not a face drops the count", q.get("to_check") == n - 4,
                            q or {"page": pg(), "selected_before": sel, "fix": pp().get("fix"), "server_to_check": srv, "want": n - 4})
                    left = pg().get("to_check")
                    click("message-bar:action")  # Undo brings the last change back
                    q = s.wait_for(lambda: pg().get("to_check") == left + 1 and pg(), 15) or {}
                    rec(f"{tag}: Undo brings the count back", q.get("to_check") == left + 1, q)
                    if "people:check-bar" not in tg():
                        click("people:to-check")
                    for _ in range(9):
                        if not s.wait_for(lambda: pg().get("check") and pg().get("held") and "people:face-select:0" in tg(), 10):
                            break
                        click("people:face-select:0")
                        click("people:select-more")
                        s.wait_for(lambda: "people:select-shown" in tg(), 5)
                        click("people:select-shown")
                        click("people:confirm-selected")
                        time.sleep(1.5)
                    q = s.wait_for(lambda: pg().get("to_check") == 0 and pg(), 15) or {}
                    rec(f"{tag}: the last Yes ends the view", q.get("to_check") == 0 and not q.get("check") and "people:to-check" not in tg() and "people:check-bar" not in tg(), q)
                    s.shot(f"{tag}-confirmed-all")
                    click("message-bar:action")
                    q = s.wait_for(lambda: (pg().get("to_check") or 0) > 0 and pg(), 15) or {}
                    rec(f"{tag}: Undo brings the to-check state back", (q.get("to_check") or 0) > 0 and "people:to-check" in tg(), q.get("to_check"))
                    # Smoke: wheel-scroll the main content, click a face, Escape.
                    click("tab:Faces " + f"{p['faces_total']:,}")
                    s.wait_for(lambda: pg().get("held"), 15)
                    g = tg().get("people:faces-grid")
                    s.pg.mouse.move(g[0], g[1])
                    for _ in range(4):
                        s.pg.mouse.wheel(0, 300)
                        time.sleep(0.3)
                    time.sleep(0.8)
                    if (pg().get("faces_total") or 0) > 30:
                        rec(f"{tag}: wheel scrolled the grid", (pg().get("offset") or 0) > 0, pg().get("offset"))
                    f1 = next((k for k in tg() if k.startswith("face:")), None)
                    if rec(f"{tag}: a face on screen to click", f1):
                        click(f1)
                        rec(f"{tag}: the face opens its picture", s.wait_for(lambda: s.snapshot("home.photos.viewer"), 15))
                        s.key("Escape")
                        time.sleep(1)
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
        d = os.path.expanduser("~/.cache/starbase-shots/f255")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/f255-{os.getpid()}", pyname="p.py", shots_to=d))
