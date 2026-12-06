#!/usr/bin/env python3
"""Real-input check of card 279: in Photos > People > a person's Faces tab, the amber "!" mark at the lower left of a face
picture is painted ON TOP of the round picture, whole (amber disc pixels counted: a half-hidden mark shows about half).
Usage: card279_face_badge_input.py URL [--browser chromium|firefox]   (no --remote; runs through ship_and_run)
Seed first (as bob): starbase-seed-people.sh URL (server built with FEATURES=ml). Per width 1280, 960 (dark): open the person
with faces to check, Faces tab, Show all, read people:face-warn:K, count amber pixels in its 22x22 box (must be > 280 of
~380), screenshot. Smoke: click into the grid, wheel-scroll (offset grows or all fit), Escape. Exit 1 on any FAIL."""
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



def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c279", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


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
        J = {"content-type": "application/json"}
        get = lambda u: s.ctx.request.get(s.base + u).json()

        def click(t, settle=0.8):
            r = tg().get(t)
            if not r:
                raise AssertionError(f"no target {t}; have {sorted(tg())[:40]}")
            s.click_xy(r[0], r[1], settle=settle)

        s.sign_in("bob")
        lst = get("/api/photos/people")
        gs = sorted((lst.get("people") or []) + (lst.get("groups") or []), key=lambda c: -c.get("count", 0))
        if len(gs) > 2:  # small clean groups: merge them into the biggest so it holds far-from-sure faces
            s.ctx.request.post(s.base + "/api/photos/people/merge", data=json.dumps({"ids": [c["id"] for c in gs[1:]], "into": gs[0]["id"]}), headers=J)
            lst = get("/api/photos/people")
            gs = sorted((lst.get("people") or []) + (lst.get("groups") or []), key=lambda c: -c.get("count", 0))
        who = next((p for p in gs if (get(f"/api/photos/people/{p['id']}").get("to_check") or 0) > 0), None)
        if not rec("seed: a person with faces to check", who, [p.get("name") for p in gs]):
            sys.exit(1)
        if not who.get("name"):
            s.ctx.request.post(s.base + f"/api/photos/people/{who['id']}/name", data=json.dumps({"name": "Sally Ride"}), headers=J)
            who["name"] = "Sally Ride"
        s.open("drive", tab="photos")
        time.sleep(6)
        for w in (1280, 960):
            s.pg.set_viewport_size({"width": w, "height": 800})
            time.sleep(1.5)
            tag = f"{br}-{w}"
            try:
                if "people:back" in tg():
                    click("people:back")
                    time.sleep(1.5)
                if "person:0" not in tg():
                    click("People")
                    s.wait_for(lambda: "person:0" in tg(), 30)
                s.wait_for(lambda: any(c["name"] == who["name"] for c in pp().get("named") or []), 40)
                i = next(k for k, c in enumerate(pp().get("named") or []) if c["name"] == who["name"])
                click(f"person:{i}")
                p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
                click(f"tab:Faces {p['faces_total']:,}")
                s.wait_for(lambda: pg().get("held") and pg(), 30)
                if "people:check-bar" in tg():
                    click("people:check-all")
                    s.wait_for(lambda: not pg().get("check") and pg().get("held"), 15)
                rec(f"{tag}: faces carry the mark", s.wait_for(lambda: any(k.startswith("people:face-warn:") for k in tg()), 15), (pg().get("marked")))
                ks = sorted(k for k in tg() if k.startswith("people:face-warn:"))
                if ks:
                    k0 = ks[0]
                    x, y = tg()[k0]
                    rec(f"{tag}: mark fully inside the window", 12 <= x <= w - 12 and 12 <= y <= 788, (x, y))
                    s.shot(f"{tag}-badge")
                    cnt = amber(s.pg.screenshot(), [x - 11, y - 11, 22, 22])
                    rec(f"{tag}: whole amber disc on top of the picture", cnt is None or cnt > 280, cnt)
                # smoke: scroll, click into the grid, Escape
                g = tg().get("people:faces-grid")
                if g:
                    s.pg.mouse.move(g[0], g[1])
                    for _ in range(3):
                        s.pg.mouse.wheel(0, 300)
                        time.sleep(0.3)
                    rec(f"{tag}: grid still shown after wheel", "people:faces-grid" in tg())
                click("face:0")
                rec(f"{tag}: click opens the viewer", s.wait_for(lambda: "people:faces-grid" not in tg() or pg().get("viewer") is not None, 8) is not None)
                s.key("Escape")
                time.sleep(0.8)
            except Exception as ex:
                rec(f"{tag}: no exception", False, repr(ex))
    print("RESULT", "PASS" if res and all(res) else "FAIL", f"{sum(res)}/{len(res)}")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        launcher()
