#!/usr/bin/env python3
"""Card 45: the detailed world map in Photos > Places and in the Info panel, with a real mouse.
The test server needs the map file (starsheets/scripts/fetch-map.sh DIR) in a folder it can read, and
SSTEST_ENV='-e STARBASE_MAP_DIR=/that/folder'. Pictures with a position come from testing/seed.py --set gps (seeded by itself).
Run:  testing/card45_world_map.py TESTN [browsers]      (ships itself to the browser box; shots in ~/.cache/starbase-shots/c45)
 1. Places: every picture of the view is shown, names don't touch each other, the credit is on screen.
 2. Dragging and the wheel move the map, and the new view fills up.
 3. The credit opens openstreetmap.org/copyright in a new tab.
 4. The Info panel's small map shows the detailed map and its credit.
 5. A server without a map file: the built-in map, no piece is asked for.
 6. Signed out: nobody gets the map.
Exit 1 on any FAIL."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

SEEDS = ["gps"]
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def run(s, b):
    m = lambda: s.snapshot("home.photos.map") or {}
    f = lambda: m().get("fine") or {}
    full = lambda: f().get("wanted") and f()["shown"] == f()["wanted"] and not f()["asking"]
    s.hook("home:photos", on=True); time.sleep(2)
    s.click_text("photos:menu:view:places")
    if not check(s.wait_for(lambda: m().get("loaded") and m().get("stacks"), 60), f"{b}: pictures on the map"):
        return
    if not check(s.wait_for(full, 20), f"{b}: every piece of the view is there ({f().get('shown')} of {f().get('wanted')})"):
        return
    s.shot(f"{b}-1-places")

    def apart(where):
        r = [n["rect"] for n in f()["names"]]
        hit = sum(a[0] < c[0] + c[2] and c[0] < a[0] + a[2] and a[1] < c[1] + c[3] and c[1] < a[1] + a[3] for i, a in enumerate(r) for c in r[:i])
        check(len(r) > 3 and hit == 0, f"{b} {where}: {len(r)} names, {hit} touching")
        v, c = m()["view"], f()["credit"]
        check(c and c[0] >= v[0] - 1 and c[1] + c[3] <= v[1] + v[3] + 1, f"{b} {where}: the credit is on the map")
    s.hook("home:photos:map", lat=50, lon=8, zoom=5); time.sleep(1); s.wait_for(full, 20)
    apart("Europe")
    v = m()["view"]; x, y = v[0] + v[2] / 2, v[1] + v[3] / 2
    c0 = m()["centre"]
    s.pg.mouse.move(x + 150, y); s.pg.mouse.down(); s.pg.mouse.move(x, y - 40, steps=12); s.pg.mouse.up(); time.sleep(0.5)
    check(m()["centre"] != c0, f"{b}: dragging moves the map")
    z0 = m()["zoom"]
    for _ in range(4):
        s.pg.mouse.wheel(0, -120); time.sleep(0.2)
    check(s.wait_for(lambda: m()["zoom"] > z0, 5), f"{b}: the wheel zooms in ({z0:.1f} to {m()['zoom']:.1f})")
    check(s.wait_for(full, 20), f"{b}: the new view fills up")
    apart("after the wheel")
    s.shot(f"{b}-2-wheel")

    c = f()["credit"]
    s.ctx.route("**://www.openstreetmap.org/**", lambda r: r.fulfill(status=200, body="copyright page"))
    try:
        with s.ctx.expect_page(timeout=8000) as p:
            s.pg.mouse.click(c[0] + c[2] / 2, c[1] + c[3] / 2)
        check(p.value.url == "https://www.openstreetmap.org/copyright", f"{b}: the credit opens {p.value.url}")
        p.value.close()
    except Exception as e:
        check(False, f"{b}: the credit opens a page ({type(e).__name__})")

    s.hook("home:photos:tab", tab="photos"); time.sleep(2)
    s.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    s.hook("home:photos:open", index=0); time.sleep(1.5)
    if not (s.snapshot("targets") or {}).get("viewer:info:map"):
        s.click_text("viewer:info"); time.sleep(1)
    if check(s.wait_for(lambda: (s.snapshot("targets") or {}).get("viewer:info:map"), 10), f"{b}: the Info panel has its small map"):
        check(s.wait_for(full, 15) and f()["credit"], f"{b}: the small map is the detailed one, with its credit")
        s.shot(f"{b}-3-info")

    signed_out = s.b.new_context()
    for a in ("map", f"map/{f()['version']}/0/0/0.png"):
        st = signed_out.request.get(f"{s.base}/api/photos/{a}").status
        check(st == 401, f"{b}: signed out, {a.split('/')[0]} answers {st}")
    signed_out.close()

    asked = []
    s.pg.on("request", lambda r: asked.append(r.url) if "/api/photos/map/" in r.url else None)
    s.pg.route("**/api/photos/map", lambda r: r.fulfill(status=200, content_type="application/json", body='{"map":null}'))
    s.open("drive"); s.hook("home:photos", on=True); time.sleep(2)
    s.click_text("photos:menu:view:places")
    check(s.wait_for(lambda: m().get("loaded") and m().get("stacks") and f().get("settled"), 30), f"{b} without a map file: pictures on the map")
    time.sleep(1)
    check(not asked and not f().get("version") and not f().get("credit"), f"{b} without a map file: the built-in map, nothing asked ({len(asked)})")
    s.shot(f"{b}-4-built-in")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    if a[:1] == ["--testn"]:
        a = a[1:]
    for b in a[1:] or ["chromium", "firefox"]:
        with Session(b, testn=int(a[0]), outdir="shots", theme="dark") as s:
            s.sign_in("ada").open("drive")
            run(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c45map", shots_to=os.path.expanduser("~/.cache/starbase-shots/c45")))
