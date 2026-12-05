#!/usr/bin/env python3
"""Real-input check of card 255: on a person's page the "N to check" button (target people:to-check) always shows
something: Faces tab, least sure first, grid at the top, and for 1.5 s an amber ring round the N faces to check.
Usage: card255_to_check_input.py URL [--browser chromium|firefox]   (no --remote; runs through ship_and_run)
Seed first (as bob): starbase-seed-people.sh URL, then name a person that has faces under the sure line (to_check > 0).
Per width 1280, 960 (dark), for the first named person with to_check > 0, from (a) the Photos tab and (b) a Faces tab
scrolled down and sorted Newest: real mouse click on people:to-check -> tab faces, sort sure, offset 0, flash on,
amber pixels on the first face (screenshot taken at once), ring gone 2.5 s later. Then the smoke: wheel-scroll the
grid (offset grows), click a face (viewer opens), Escape. Shots <browser>-<w>-{photos,faces}-after-click.png."""
import io, os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def amber(png, rect):
    """Count amber ring pixels (255,193,7 +-30) inside rect=[x,y,w,h] of a full-page PNG; None when PIL is missing."""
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
            n += abs(r - 255) < 30 and abs(g - 193) < 30 and b < 60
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

        s.sign_in("bob")
        lst = s.ctx.request.get(s.base + "/api/photos/people").json()
        who = None
        for p in lst.get("people") or []:
            r = s.ctx.request.get(s.base + f"/api/photos/people/{p['id']}")
            if p.get("name") and r.ok and (r.json().get("to_check") or 0) > 0:
                who = p["name"]
                break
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
                    click(f"person:{i}")
                    p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
                    rec(f"{tag}: opens on Photos", p.get("tab") == "photos", p)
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
                    click("people:to-check", settle=0.05)
                    png = s.pg.screenshot()
                    q = s.wait_for(lambda: pg().get("tab") == "faces" and pg(), 10) or {}
                    rec(f"{tag}: Faces tab shown", q.get("tab") == "faces", q.get("tab"))
                    rec(f"{tag}: least sure first", q.get("sort") == "sure", q.get("sort"))
                    rec(f"{tag}: top of the grid", (q.get("offset") or 0) < 1, q.get("offset"))
                    rec(f"{tag}: ring is on", q.get("flash"), q.get("flash"))
                    f0 = tg().get("face:0")
                    if rec(f"{tag}: first face on screen", f0):
                        cnt = amber(png, [f0[0] - 70, f0[1] - 70, 140, 140])
                        rec(f"{tag}: amber ring pixels on face 0", cnt is None or cnt > 40, cnt)
                    s.shot(f"{tag}-after-click")
                    time.sleep(2.5)
                    rec(f"{tag}: ring gone after 1.5 s", not pg().get("flash"), pg().get("flash"))
                    # Smoke: wheel-scroll the main content, click a face, Escape.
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
