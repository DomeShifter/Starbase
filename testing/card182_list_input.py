#!/usr/bin/env python3
# Last updated: 2026-12-02T11:51:18Z
"""Real-input check of card 182 step 4 (People list layout), as the FAMILY account bob. NOT run by the build helper.
Usage: card182_list_input.py URL [--browser chromium|firefox] (seed first as for card182_people_merge_input.py).
Per width 1280 and 640: Drive > Photos > People (photos:menu:view:people).
List: meta line (people:meta) reads "N people · M not named yet"; headings in order Same person? (people:same-heading,
only when the seed has a question) above Named (people:named-heading) above Not named yet (people:groups-heading);
no Skip button (no people:same-skip target). Same person?: Yes (people:same-yes) -> message bar "Merged … · Undo",
question gone; Undo (message-bar:action) -> "Merge undone", entry count back. A missing question = FAIL (say so).
Hide: right-click card person:<last> -> Hide (people:ctx-ignore) -> folded row people:hidden-row shows; click it
(hidden_open true) -> Show again (people:unignore:0) -> the entry is back, the row gone or one less.
Smoke: click the list, wheel-scroll (a card moves). Shots <browser>-<w>-{list,yes,undo,hidden,shown}. Exit 1 on FAIL."""
import sys, time


def main():
    from starbase_ui import Session
    a = sys.argv[1:]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        mg = lambda: pp().get("merge") or {}
        count = lambda: len(pp().get("named") or []) + (pp().get("groups_total") or 0)
        def click(t, button=1):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}")
            s.click_xy(r[0], r[1], button=button); time.sleep(0.8)
        def wait(f, secs=8):
            t = time.time()
            while time.time() - t < secs:
                if f(): return True
                time.sleep(0.4)
            return False
        s.sign_in("bob")
        s.open("drive", tab="photos"); time.sleep(6)
        for w in (1280, 640):
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            try:
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)
                if not pp().get("named") and not pp().get("groups"): click("photos:menu:view:people")
                wait(lambda: count() > 1, 15)
                t = tg(); shot = lambda k: s.shot(f"{br}-{w}-{k}")
                shot("list")
                rec(f"{w} meta line", "not named yet" in (pp().get("meta") or "") or "people" in (pp().get("meta") or ""), pp().get("meta"))
                ys = [t[k][1] for k in ("people:same-heading", "people:named-heading", "people:groups-heading") if k in t]
                rec(f"{w} heading order", ys == sorted(ys) and len(ys) >= 2, ys)
                rec(f"{w} no Skip", not any(k.startswith("people:same-skip") for k in t))
                before = count()
                if "people:same-yes" not in t:
                    rec(f"{w} a Same person? question to answer", False, "seed has no borderline face")
                else:
                    click("people:same-yes")
                    rec(f"{w} Yes -> Merged · Undo", wait(lambda: (mg().get("note") or "").startswith("Merged") and mg().get("note_undo")), mg())
                    shot("yes")
                    click("message-bar:action")
                    rec(f"{w} Undo -> Merge undone, count back", wait(lambda: mg().get("note") == "Merge undone" and count() == before), (count(), before))
                    shot("undo")
                cards = sorted(k for k in tg() if k.startswith("person:"))
                hid0 = pp().get("hidden_tiles") or 0
                click(cards[-1], button=3); click("people:ctx-ignore")
                rec(f"{w} Hide -> Hidden people +1", wait(lambda: (pp().get("hidden_tiles") or 0) == hid0 + 1), pp().get("hidden_tiles"))
                if not pp().get("hidden_open"): click("people:hidden-row")
                rec(f"{w} Hidden people opens", pp().get("hidden_open")); shot("hidden")
                click("people:unignore:0")
                rec(f"{w} Show again -> back", wait(lambda: (pp().get("hidden_tiles") or 0) == hid0 and count() == before), (count(), before))
                shot("shown")
                y0 = tg().get(cards[0], [0, 0])[1]
                s.pg.mouse.move(w / 2, 500); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                rec(f"{w} wheel scrolls the list", tg().get(cards[0], [0, y0])[1] != y0)
            except Exception as e:
                rec(f"{w} run", False, e)
    print("ALL PASS" if all(res) and res else "FAILED")
    sys.exit(0 if all(res) and res else 1)


if __name__ == "__main__":
    main()
