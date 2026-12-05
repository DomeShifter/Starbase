#!/usr/bin/env python3
"""Real-input check of card 272: Photos > People face-selection bar fits narrow windows. Usage:
card272_people_bar_input.py URL [--browser chromium|firefox]. Seed first (shell, as bob): starbase-seed-people.sh URL.
At 640 and 1280 (dark): open the person with most faces > Faces tab > Select faces, tick a face: the bar's buttons are all
inside the window and the first face (people:face-select:0) is not pushed off the left edge; then Remove that face, Yes ->
the faces total drops by one (card 257's R case). Smoke: click into a card, wheel-scroll. Exit 1 on any FAIL."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c272", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)

    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        pg = lambda: pp().get("page") or {}
        cards = lambda: (pp().get("named") or []) + (pp().get("groups") or [])

        def click(t, settle=0.8):
            x, y = s.scroll_to(t, secs=20)
            s.click_xy(x, y, settle=settle)

        s.sign_in("bob")
        s.open("drive", tab="photos"); time.sleep(6)
        if "person:0" not in tg():
            click("People") if "People" in tg() else click("photos:menu:view:people")
        s.wait_for(lambda: "person:0" in tg(), 30)
        bar = ["people:remove-selected", "people:confirm-selected", "people:notface-selected", "people:hide-selected", "people:select-shown", "people:select-next", "people:select-cancel"]
        for w in (640, 1280):
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            tag = f"{br}-{w}"
            if "people:back" in tg(): click("people:back"); time.sleep(1.5)
            s.wait_for(lambda: "person:0" in tg(), 20)
            cs = cards(); big = max(cs, key=lambda c: c["count"])
            click(f"person:{[c['id'] for c in cs].index(big['id'])}"); p = s.wait_for(lambda: pg().get("faces_total") and pg(), 30) or {}
            click(f"tab:Faces {p.get('faces_total', 0):,}"); s.wait_for(lambda: pg().get("tab") == "faces" and pg().get("held"), 30)
            t0 = pg().get("faces_total")
            click("people:select-faces"); s.wait_for(lambda: "people:face-select:0" in tg(), 20)
            click("people:face-select:0"); s.wait_for(lambda: "people:remove-selected" in tg(), 10); time.sleep(0.8)
            t = tg()
            out = [k for k in bar if k not in t or not (0 <= t[k][0] <= w)]
            rec(f"{tag} bar: every button inside the window", not out, (out, {k: t.get(k) for k in bar}))
            f0 = t.get("people:face-select:0")
            rec(f"{tag} grid: first face not pushed off the left", bool(f0) and f0[0] > 0, f0)
            s.shot(f"{tag}-bar")
            click("people:remove-selected"); s.wait_for(lambda: "people:remove-yes" in tg(), 10)
            click("people:remove-yes", settle=0.3); s.shot(f"{tag}-after-remove")
            s.wait_for(lambda: (pg().get("faces_total") or 0) == (t0 or 0) - 1, 15)
            rec(f"{tag} R: face removed", (pg().get("faces_total") or 0) == (t0 or 0) - 1, (t0, pg().get("faces_total"), sorted(k for k in tg() if k.startswith("people:"))[:25]))
            r = tg().get("people:select-cancel") or tg().get("people:back")
            if r: s.pg.mouse.move(r[0], r[1]); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
            click("people:back"); rec(f"{tag} smoke: back to the list", s.wait_for(lambda: "person:0" in tg(), 10), "")
    print(f"{sum(res)}/{len(res)} PASS", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
