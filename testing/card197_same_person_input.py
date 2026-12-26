#!/usr/bin/env python3
# Last updated: 2026-12-02T22:03:32Z
"""Real-input check of card 197 (+186): Photos > People "Same person?" boxes. NOT run by the build helper.
Usage: card197_same_person_input.py URL [--browser chromium|firefox] [--user U --password P]
Needs 3+ "Same person?" questions for the account (seed as for card182_people_merge_input.py; fewer = FAIL, say so).
Per width 1280 then 960: Drive > Photos > People (photos:menu:view:people).
 1. Layout: people:same-card:K boxes, per row the same top y (+-1 px); all the same height and width (+-1 px),
    >= 300 px wide, <= 160 px tall (no letter-per-line text), none past the window's right edge (card 186/197).
    Unnamed suggestion reads "Same person?" (look at the shot), never "Is this this person?".
 2. Yes twice fast on the first card with a Yes (at most 3 faces, card 650; people:same-yes:K, two clicks 80 ms apart, same spot): the box is gone at once
    (home.photos.people.questions one less, its face in people.answered, within 0.5 s); no red message
    (home.photos.error stays null for 6 s); "Merged ... · Undo" bar shows.
 3. No on the next card (people:same-no:0): box gone at once, no red message.
 4. Wait 8 s (list refreshes): the answered boxes do not come back; the cards left are still top-aligned, equal height.
 5. Every people:same-faces:K: shot it; both circles show a face (look at the shot: no blank circle).
 6. Smoke: wheel-scroll the list (a card moves).
Shots <browser>-<w>-{before,after-yes,after-no,settled}. Exit 1 on FAIL."""
import sys, time


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]  # ship_and_run puts --remote first
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    user = a[a.index("--user") + 1] if "--user" in a else "bob"
    pw = a[a.index("--password") + 1] if "--password" in a else None
    widths = [int(x) for x in a[a.index("--widths") + 1].split(",")] if "--widths" in a else [1280, 960]  # one width per seeded set
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        err = lambda: s.snapshot("home.photos.error")
        def wait(f, secs=8):
            t = time.time()
            while time.time() - t < secs:
                if f(): return True
                time.sleep(0.1)
            return False
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1])
        def cards():
            t = tg()
            return [t[k] for k in sorted((k for k in t if k.startswith("people:same-card:")), key=lambda k: int(k.rsplit(":", 1)[1]))]
        def even(w, when):
            # targets = centre [x, y]; target_sizes = [w, h] (house.rs), so top = y - h/2
            t, sz = tg(), s.snapshot("target_sizes") or {}
            ks = sorted((k for k in t if k.startswith("people:same-card:")), key=lambda k: int(k.rsplit(":", 1)[1]))
            if not ks or any(k not in sz for k in ks):
                rec(f"{w} {when}: card rects", False, f"cards {ks} sizes missing"); return
            cs = [(t[k][0], t[k][1], sz[k][0], sz[k][1]) for k in ks]
            tops = [c[1] - c[3] / 2 for c in cs]
            hs, ws = [c[3] for c in cs], [c[2] for c in cs]
            rights = [c[0] + c[2] / 2 for c in cs]
            # Cards may wrap onto a 2nd row (narrow page): each row top-aligned, cards in order.
            rows = []
            for top in tops:
                if rows and abs(top - rows[-1][0]) <= 1: rows[-1].append(top)
                else: rows.append([top])
            rec(f"{w} {when}: boxes top-aligned per row", cs and all(max(r) - min(r) <= 1 for r in rows), tops)
            rec(f"{w} {when}: boxes equal height", cs and max(hs) - min(hs) <= 1, hs)
            # Design (card 197 design fail): equal widths, never squeezed (letter-per-line text made
            # them 438 px tall), never past the window's right edge.
            rec(f"{w} {when}: boxes equal width, >= 300 px", cs and max(ws) - min(ws) <= 1 and min(ws) >= min(300, w - 40), ws)
            rec(f"{w} {when}: boxes short (no letter-per-line text)", cs and max(hs) <= 160, hs)
            rec(f"{w} {when}: no box past the right edge", cs and max(rights) <= w, rights)
            # Visual check: "See all" shares the heading's centre line (it sat 6 px lower) and appears only
            # when there are more questions than shown.
            t = tg(); hd, sa = t.get("people:same-heading"), t.get("people:same-all")
            rec(f"{w} {when}: heading present", hd is not None, sorted(k for k in t if k.startswith("people:same"))[:6])
            if sa is not None:
                rec(f"{w} {when}: See all on the heading's centre line", hd is not None and abs(sa[1] - hd[1]) <= 2, (hd, sa))
        def no_red(w, what):
            ok = not wait(lambda: err() is not None, 6)
            rec(f"{w} {what}: no red message", ok, err())
        s.sign_in(user, pw)
        s.open("drive", tab="photos"); time.sleep(6)
        for w in widths:
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            try:
                if "photos:menu:view:people" not in tg() and "photos:menu" in tg(): click("photos:menu"); time.sleep(0.8)
                click("photos:menu:view:people"); time.sleep(0.8)
                if "photos:menu:drawer" in tg(): s.pg.keyboard.press("Escape")
                if not wait(lambda: "people:same-heading" in tg(), 15):
                    raise AssertionError("no Same person? heading: seed questions first")
                q0 = pp().get("questions") or 0
                rec(f"{w} three questions to start", q0 >= 3, q0)
                s.shot(f"{br}-{w}-before"); even(w, "before")
                yes = sorted((k for k in tg() if k.startswith("people:same-yes:")), key=lambda k: int(k.rsplit(":", 1)[1]))
                if not yes: raise AssertionError("every question on screen has more than 3 faces (no Yes, card 650): seed a smaller one")
                awake = lambda which: wait(lambda: ((pp().get("same") or [{}])[0].get("awake") or [0, 0])[which])  # Yes and No sleep a second
                wait(lambda: pp()["same"][int(yes[0].rsplit(":", 1)[1])]["awake"][0]); a0 = len(pp().get("answered") or [])
                r = tg()[yes[0]]
                s.click_xy(r[0], r[1], settle=0.08); s.click_xy(r[0], r[1])  # settle: 0.8 s by default, that is no double click
                rec(f"{w} Yes: box gone at once", wait(lambda: (pp().get("questions") or 0) == q0 - 1 or len(pp().get("answered") or []) >= 1, 0.5), pp().get("answered"))
                time.sleep(0.6); rec(f"{w} Yes twice fast answers one question", len(pp().get("answered") or []) == a0 + 1, pp().get("answered"))
                no_red(w, "Yes twice")
                s.shot(f"{br}-{w}-after-yes")
                a1 = len(pp().get("answered") or [])  # count-based was racy: a refresh can bring a new question in
                if "people:same-no:0" in tg():
                    awake(1); click("people:same-no:0")
                    rec(f"{w} No: box gone at once", wait(lambda: len(pp().get("answered") or []) > a1, 0.5), pp().get("answered"))
                    no_red(w, "No")
                    s.shot(f"{br}-{w}-after-no")
                gone = list(pp().get("answered") or [])
                time.sleep(8)
                rec(f"{w} answered stay gone after refresh", set(gone) <= set(pp().get("answered") or []), gone)
                even(w, "settled")
                for k in range(len(cards())):
                    s.shot(f"{br}-{w}-faces-{k}")  # look: both circles show a face
                s.shot(f"{br}-{w}-settled")
                before = cards()
                s.pg.mouse.move(w / 2, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                rec(f"{w} wheel scroll moves the list", before and cards() != before, (before, cards()))
                gs = pp().get("groups") or []
                nn, t0 = len(pp().get("named") or []), tg()
                # only a name box inside the 800 px viewport: a click below it lands nowhere (script fault, not the app)
                vis = [f"people:name:{nn + i}" for i, g in enumerate(gs) if not g.get("name")]
                nt = next((t for t in vis if t in t0 and 40 < t0[t][1] < 760), None)
                for _ in range(8):  # scroll the list down until an unnamed person's name box is on screen
                    if nt is not None: break
                    s.pg.mouse.move(w / 2, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.6); t0 = tg()
                    nt = next((t for t in vis if t in t0 and 40 < t0[t][1] < 760), None)
                if nt is None:
                    rec(f"{w} smoke: a name box to type into", False, f"none of {vis[:4]} inside the viewport")
                else:
                    click(nt); time.sleep(0.4); ed = pp().get("editing"); s.pg.keyboard.type("Zq"); time.sleep(0.8)
                    rec(f"{w} smoke: typing reaches the name box", (pp().get("naming") or {}).get("text") == "Zq", (nt, tg().get(nt), ed, pp().get("editing"), pp().get("naming")))
                    s.pg.keyboard.press("Escape"); time.sleep(0.8)
                s.pg.mouse.move(w / 2, 400); s.pg.mouse.wheel(0, -3000); time.sleep(0.8)
            except AssertionError as e:
                rec(f"{w} run", False, e)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
