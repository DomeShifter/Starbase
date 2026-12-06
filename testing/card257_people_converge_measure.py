#!/usr/bin/env python3
"""Measure (card 257): with People open while face recognition runs, how long until each new server person/group shows
on the page (no reload). Polls the API and the page snapshot every 250 ms for SECS (default 300).
Usage: card257_people_converge_measure.py URL [--browser chromium|firefox] [--secs N]. Start it before seeding."""
import os, sys, time, statistics
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c257m", pyname="m.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    secs = float(a[a.index("--secs") + 1]) if "--secs" in a else 300
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        s.sign_in("bob")
        s.open("drive", tab="photos"); time.sleep(6)
        for t in ("People", "photos:menu:view:people"):
            if t in tg():
                r = tg()[t]; s.click_xy(r[0], r[1], settle=1); break
        print("people open:", pp().get("view"), "targets", sorted(t for t in tg() if "people" in t)[:8], flush=True)
        srv_first, page_first, t0, last_srv, last_page = {}, {}, time.time(), set(), set()
        while time.time() - t0 < secs:
            t = round(time.time() - t0, 2)
            try:
                d = s.ctx.request.get(s.base + "/api/photos/people").json()
            except Exception as e:
                print(t, "api error", e, flush=True); time.sleep(0.25); continue
            srv = {c["id"]: c.get("count") for c in (d.get("people") or []) + (d.get("groups") or [])}
            p = pp()
            page = {c["id"]: c.get("count") for c in (p.get("named") or []) + (p.get("groups") or [])}
            for i in srv:
                srv_first.setdefault(i, t)
            for i in page:
                page_first.setdefault(i, t)
            if set(srv) != last_srv or set(page) != last_page or int(t) % 30 == 0 and t - int(t) < 0.3:
                print(t, "srv", len(srv), "page", len(page), "prog", d.get("progress"), "on", d.get("on"),
                      "view", p.get("view"), "pon", p.get("on"), "pprog", p.get("progress"), "inst", p.get("instant"), "only-srv", sorted(set(srv) - set(page)), "only-page", sorted(set(page) - set(srv)), flush=True)
                last_srv, last_page = set(srv), set(page)
            time.sleep(0.25)
        lag = {i: round(page_first[i] - srv_first[i], 2) for i in srv_first if i in page_first}
        never = sorted(i for i in last_srv if i not in page_first)
        print("FINAL srv", len(last_srv), "page", len(last_page), "only-srv", sorted(last_srv - last_page), flush=True)
        print("LAG per id (s):", lag, flush=True)
        if lag:
            v = list(lag.values()); print(f"RESULT median {statistics.median(v):.2f}s max {max(v):.2f}s n={len(v)} never={never}", flush=True)
        else:
            print("RESULT no groups seen", "never", never, flush=True)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
