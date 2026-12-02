#!/usr/bin/env python3
# Last updated: 2026-12-02T20:41:23Z
"""Real-input check of card 198: typing a name on a People card must not move the grid.
Usage: card198_people_name_box_input.py URL [--browser chromium|firefox] [--user bob]
Seed first (10+ not-named faces): card182_people_merge_api_check.py URL --user bob --password bobspassword --pics DIR
--owner ada --owner-password adapassword.
Per width 1280, 960: Drive > Photos > People (photos:menu:view:people). In "Not named yet" pick a card in the middle
of the first full row; note every card's rect (person:N, from targets + target_sizes). Click its "Add a name"
(people:name:N) -> editing set, the name box (people:name:N) is exactly the card's width and inside the card, and
every card rect is unchanged (no wider card, no early wrap, no staggered row). Type a very long name -> rects still
unchanged. Ctrl+A, type a unique name, Enter -> editing ends, that name is in the Named list. Smoke: wheel-scroll
the list (a card moves). Shots <browser>-<w>-{before,editing,long,saved}. Exit 1 on any FAIL; missing data = FAIL."""
import os, sys, time


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, user = a[0].rstrip("/"), opt("--browser", "chromium"), opt("--user", "bob")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        sz = lambda: s.snapshot("target_sizes") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        def rects():
            c, z = tg(), sz()
            out = {}
            for k, (x, y) in c.items():
                if k.startswith("person:") and k in z:
                    w, h = z[k]
                    out[k] = (round(x - w / 2, 1), round(y - h / 2, 1), round(w, 1), round(h, 1))
            return out
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1]); time.sleep(0.8)
        s.sign_in(user)
        s.open("drive", tab="photos"); time.sleep(6)
        for w in (1280, 960):
            s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(1.5)
            try:
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)
                # The People data is loaded before the page is shown: open the page unless its cards are drawn.
                if not any(k.startswith("person:") for k in tg()):
                    click("photos:menu:view:people")
                for _ in range(30):
                    if len(pp().get("groups") or []) >= 10 and any(k.startswith("person:") for k in tg()): break
                    time.sleep(0.5)
                named = len(pp().get("named") or [])
                rec(f"{w}: 10+ not-named faces", len(pp().get("groups") or []) >= 10, len(pp().get("groups") or []))
                before = rects()
                # The first row of "Not named yet": cards after the named ones sharing the first group's top.
                first = before.get(f"person:{named}")
                if not first: raise AssertionError(f"no not-named card person:{named}; cards {sorted(before)[:6]} targets {sorted(k for k in tg() if k.startswith('person'))[:6]} sizes {len(sz())} people keys {sorted(pp())}")
                row = sorted((v[0], int(k.split(":")[1])) for k, v in before.items() if v[1] == first[1] and int(k.split(":")[1]) >= named)
                rec(f"{w}: a row of 3+ cards", len(row) >= 3, row)
                n = row[len(row) // 2][1]
                s.shot(f"{br}-{w}-before")
                click(f"people:name:{n}"); time.sleep(0.5)
                rec(f"{w}: Add a name opens the box", pp().get("editing"), pp().get("editing"))
                card, box = before[f"person:{n}"], sz().get(f"people:name:{n}")
                bc = tg().get(f"people:name:{n}")
                rec(f"{w}: box is the card's width", box and abs(box[0] - card[2]) < 0.6, (box, card))
                rec(f"{w}: box inside the card", bc and card[0] <= bc[0] - box[0] / 2 + 0.5 and bc[0] + box[0] / 2 <= card[0] + card[2] + 0.5, (bc, box, card))
                # Alignment (James 2026-12-02 visual check): measured from the hook's rects.
                cc, cz = tg().get(f"person:{n}:count"), sz().get(f"person:{n}:count")
                gap = cc and bc and box and (cc[1] - cz[1] / 2) - (bc[1] + box[1] / 2)
                rec(f"{w}: name box >= 8 px above the pictures line", gap is not None and gap >= 7.5, gap)
                t, z = tg(), sz()
                def mid(k): return t[k][1] if k in t and k in z else None
                hm, am = mid("people:groups-heading"), mid("people:groups-all")
                rec(f"{w}: See all level with Not named yet", hm is not None and am is not None and abs(hm - am) <= 1.0, (hm, am))
                mm, sm = mid("people:meta"), mid("people:select")
                rec(f"{w}: count line centred with Select", mm is not None and sm is not None and abs(mm - sm) <= 1.0, (mm, sm))
                after = rects()
                rec(f"{w}: no card moved while editing", after == before, {k: (before.get(k), v) for k, v in after.items() if before.get(k) != v})
                s.shot(f"{br}-{w}-editing")
                s.pg.keyboard.type("A very long name that is far wider than the card itself"); time.sleep(1)
                rec(f"{w}: no card moved with a long name", rects() == before, "")
                s.shot(f"{br}-{w}-long")
                name = f"Card198 {w} {int(time.time()) % 100000}"
                s.pg.keyboard.press("Control+A"); s.pg.keyboard.type(name); time.sleep(0.5)
                s.pg.keyboard.press("Enter"); time.sleep(2.5)
                rec(f"{w}: Enter ends editing", not pp().get("editing"), pp().get("editing"))
                saved = any(name in str(c) for c in pp().get("named") or [])
                rec(f"{w}: name saved", saved, name)
                s.shot(f"{br}-{w}-saved")
                # Smoke: a short window so the page overflows (18 faces fit in 900 px), then wheel over the cards.
                s.pg.set_viewport_size({"width": w, "height": 520}); time.sleep(1.5)
                top = rects()
                if not top: raise AssertionError("no cards drawn before the wheel")
                s.pg.mouse.move(w / 2, 400); s.pg.mouse.wheel(0, 400); time.sleep(1)
                rec(f"{w}: wheel scrolls the list", rects() != top, "")
                s.pg.mouse.wheel(0, -2000); time.sleep(0.8)
                s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(1)
            except Exception as e:
                import traceback; traceback.print_exc(limit=4)
                rec(f"{w}: {e}", False)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/p198")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/p198-{os.getpid()}", pyname="p.py", extra={}, shots_to=d))
