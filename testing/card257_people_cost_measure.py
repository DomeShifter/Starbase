#!/usr/bin/env python3
"""Cost check (card 257): People page open and idle for SECS (default 180), signed in through the kit's session.
Prints the page's own requests per minute (by path) and the time of a signed-in GET /api/photos/people every 5 s.
Usage: card257_people_cost_measure.py URL [--browser chromium|firefox] [--secs N]. Seed the server first."""
import os, sys, time, statistics, collections
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c257c", pyname="c.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    secs = float(a[a.index("--secs") + 1]) if "--secs" in a else 180
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        s.sign_in("bob")
        s.open("drive", tab="photos"); time.sleep(6)
        for t in ("People", "photos:menu:view:people"):
            if t in tg():
                r = tg()[t]; s.click_xy(r[0], r[1], settle=1); break
        time.sleep(3)
        print("people open: view", pp().get("view"), "named", len(pp().get("named") or []), "groups", len(pp().get("groups") or []), flush=True)
        t0 = time.time(); reqs = []
        s.pg.on("request", lambda r: reqs.append((time.time() - t0, r.method, r.url.split(base)[-1].split("?")[0]) if "/api/" in r.url else None))
        times = []
        while time.time() - t0 < secs:
            t1 = time.time()
            r = s.ctx.request.get(s.base + "/api/photos/people")
            times.append((time.time() - t1) * 1000)
            if r.status != 200: print("status", r.status, flush=True)
            time.sleep(5)
        reqs = [r for r in reqs if r]
        per = collections.Counter(r[2] for r in reqs)
        print(f"RESULT page requests {len(reqs)} in {secs:.0f}s = {len(reqs) * 60 / secs:.1f}/min", dict(per), flush=True)
        print(f"RESULT signed-in GET /api/photos/people: median {statistics.median(times):.1f} ms max {max(times):.1f} ms n={len(times)}", flush=True)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
