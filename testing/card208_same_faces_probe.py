#!/usr/bin/env python3
# Last updated: 2026-12-03T07:41:25Z
"""Card 208, real browser: do 'Same person?' faces stay once shown, and how long until all are in?
    starbase-browser-kit run card208 testing/card208_same_faces_probe.py [--browser firefox] [--secs 90] [--answer 3]
Runs as the test owner `ada` (seed first, from any machine, as ada: testing/seed_people_questions.py, then many
more face pictures so face finding is still running while this watches). Opens Photos > People with "See all"
on and, every 250 ms, reads the test hook's `home.photos.people.same` (per shown card: the faces asked for, the
face held from before a list re-read, whether each circle had a picture). Records every face-picture request
(url, start/finish ms, status). Then presses Yes/No (real clicks on people:same-yes/no) on --answer cards.
Prints: each time a card's asked-for face changed (the list re-read swapping it), every circle that went from
a picture to empty (a BLANK), the time until every circle had a picture, and request timings.
FAIL when any circle that had a picture later shows empty while its card stays."""
import argparse, json, statistics, sys, time
from starbase_browser import session

ap = argparse.ArgumentParser()
ap.add_argument("--browser", default="chromium"); ap.add_argument("--secs", type=float, default=90)
ap.add_argument("--answer", type=int, default=3)
a = ap.parse_args()

with session(browser=a.browser) as s:
    ctx = s.owner_ctx(); pg = ctx.new_page(); t0 = time.monotonic()
    ms = lambda: round((time.monotonic() - t0) * 1000)
    reqs = {}
    pg.on("request", lambda r: "/people/face/" in r.url and reqs.setdefault(r.url, {"start": ms()}))
    def fin(r):
        if "/people/face/" in r.url and r.url in reqs:
            reqs[r.url]["done"] = ms(); resp = r.response(); reqs[r.url]["status"] = resp.status if resp else 0
    pg.on("requestfinished", fin); pg.on("requestfailed", lambda r: reqs.get(r.url, {}).update(done=ms(), status=-1))
    pg.goto(s.base + "/?test", wait_until="commit")
    pg.wait_for_function("window.starsheets", timeout=180000)
    call = lambda e: json.loads(pg.evaluate(f"starsheets.wait({e})"))
    run = lambda t, **kw: call(f"starsheets.run({json.dumps(t)},{json.dumps(kw)})")
    state = lambda: (call("starsheets.state()").get("ok") or {}).get("home", {}).get("photos", {}).get("people", {}) or {}
    run("home:photos", on=True); time.sleep(1); run("home:photos:tab", tab="people")
    t_open = ms(); print(f"{a.browser}: People opened at {t_open} ms", flush=True)
    had, asked, blanks, all_in, seen_any, answered = {}, {}, [], None, False, 0
    grey, swaps = set(), 0
    end = time.monotonic() + a.secs
    while time.monotonic() < end:
        st = state(); same = st.get("same") or []
        if same and not st.get("same_all") and st.get("questions", 0) > len(same):
            r = ((call("starsheets.state()").get("ok") or {}).get("targets") or {}).get("people:same-all")
            if r: pg.mouse.click(r[0], r[1]); time.sleep(0.3)
        for c in same:
            q = c["face"]
            if asked.get(q, (c["a"], c["b"])) != (c["a"], c["b"]):
                swaps += 1
                print(f"{ms():6} ms card {q}: list re-read changed faces {asked[q]} -> {(c['a'], c['b'])}, held {c['held']}", flush=True)
            asked[q] = (c["a"], c["b"])
            for i, d in enumerate(c["drawn"]):
                if not d: grey.add((q, i))
                if d: had[(q, i)] = True
                elif had.get((q, i)):
                    blanks.append((ms(), q, i, c)); had[(q, i)] = False
                    print(f"{ms():6} ms BLANK card {q} face {'ab'[i]} {c}", flush=True)
        if same: seen_any = True
        if same and all(all(c["drawn"]) for c in same) and all_in is None:
            all_in = ms() - t_open; print(f"{ms():6} ms all {len(same)} cards show both faces", flush=True)
        if all_in is not None and answered < a.answer and len(same) > 1 and all(all(c.get("awake", [1, 1])[1:]) for c in same):
            # Real click on the first card's Yes, then No (positions from the test hook, never guessed).
            tg = (call("starsheets.state()").get("ok") or {}).get("targets") or {}
            # A question about more than 3 faces has no Yes (card 650): the first card that has one.
            yes = sorted((k for k in tg if k.startswith("people:same-yes:")), key=lambda k: int(k.rsplit(":", 1)[1]))
            r = tg.get("people:same-no") if answered % 2 or not yes else tg[yes[0]]
            if r:
                pg.mouse.click(r[0], r[1])  # targets are centres [x, y]
                answered += 1; print(f"{ms():6} ms clicked {'No' if answered % 2 == 0 or not yes else 'Yes'}", flush=True)
                time.sleep(0.5)
        time.sleep(0.25)
    s.shot(f"card208-{a.browser}", page=pg)
    done = [v["done"] - v["start"] for v in reqs.values() if "done" in v]
    print(f"face requests: {len(reqs)}, finished {len(done)}, median {statistics.median(done) if done else 0} ms, "
          f"worst {max(done) if done else 0} ms, not 200: {sum(1 for v in reqs.values() if v.get('status') not in (200, None))}")
    print(f"RESULT {a.browser}: cards seen {seen_any}, time until all faces shown {all_in} ms, blanks {len(blanks)}, grey circles {len(grey)}, swaps {swaps}, answered {answered}")
    print("REQS " + json.dumps(sorted(v["done"] - v["start"] for v in reqs.values() if "done" in v)))
    # Smoke (card 109): wheel-scroll the People page, then click the search box and type; each must take effect.
    snap = lambda: call("starsheets.state()").get("ok") or {}
    face = (snap().get("targets") or {}).get("people:same-card:0")
    smoke = face is not None
    if smoke:
        before = pg.screenshot(); pg.mouse.move(face[0], face[1]); pg.mouse.wheel(0, 900); time.sleep(1)
        smoke = pg.screenshot() != before
    srch = (snap().get("targets") or {}).get("photo-search")
    if smoke and srch:
        pg.mouse.click(srch[0], srch[1]); time.sleep(0.5); pg.keyboard.type("york", delay=40); time.sleep(1.2)
        smoke = (snap().get("home") or {}).get("photos", {}).get("query") == "york"
    else:
        smoke = False
    print(f"SMOKE {a.browser}: {'pass' if smoke else 'FAIL'} (wheel scrolls People, typing reaches photo search)")
    ok = seen_any and all_in is not None and not blanks and answered >= a.answer and smoke
    print("PASS" if ok else "FAIL"); sys.exit(0 if ok else 1)
