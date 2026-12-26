#!/usr/bin/env python3
# Last updated: 2026-12-03T17:00:00Z
"""Real-input check of card 224: Photos > People "Same person?" cards: up to 3 faces, Skip, See all.
Usage: card224_same_person_skip_input.py URL [--browser chromium|firefox] [--user U --password P]
Seed exactly as card197_same_person_input.py does (needs 3+ questions for the account).
 1. Cards show: people:same-skip:K exists next to No and Yes, or "Look at all" for more than 3 faces (same top y); people:same-faces:K is wider
    than two faces when the group has 2+ faces (snapshot home.photos.people.same[K].more).
 2. Skip on card 0 (people:same-skip:0): its face (same[0].face) is gone from the shown cards at once,
    no Yes/No sent (home.photos.people.answered unchanged), no red message.
 3. Leave People (Albums tab) and come back: the skipped question is shown again.
 4. Smoke: wheel-scroll moves the list.
Shots <browser>-224-{before,after-skip,back}. Exit 1 on FAIL."""
import sys, time


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    user = a[a.index("--user") + 1] if "--user" in a else "bob"
    pw = a[a.index("--password") + 1] if "--password" in a else None
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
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
        def to_people():
            if "photos:menu:view:people" not in tg() and "photos:menu" in tg(): click("photos:menu"); time.sleep(0.8)
            click("photos:menu:view:people"); time.sleep(0.8)
            if "photos:menu:drawer" in tg(): s.pg.keyboard.press("Escape")
            if not wait(lambda: "people:same-heading" in tg(), 15): raise AssertionError("no Same person? heading: seed questions first")
        s.sign_in(user, pw)
        s.open("drive", tab="photos"); time.sleep(6)
        try:
            to_people()
            shown = lambda: [c.get("face") for c in (pp().get("same") or [])]
            first = shown()
            rec("three questions to start", len(first) >= 3, first)
            s.shot(f"{br}-224-before")
            sz = s.snapshot("target_sizes") or {}
            main = "people:same-look:0" if "people:same-look:0" in tg() else "people:same-yes:0"  # card 650: a bigger group has no Yes
            rec("Skip sits beside Yes and No", all(k in tg() for k in ("people:same-skip:0", main, "people:same-no:0"))
                and abs(tg()["people:same-skip:0"][1] - tg()[main][1]) <= 1, sorted(k for k in tg() if k.startswith("people:same-s")))
            multi = [c for c in (pp().get("same") or []) if c.get("more")]
            if multi:
                k = (pp().get("same") or []).index(multi[0])
                rec("a group card is wider in faces than two circles", sz.get(f"people:same-faces:{k}", [0])[0] > 2 * 56 + 16, sz.get(f"people:same-faces:{k}"))
            ans0 = list(pp().get("answered") or [])
            click("people:same-skip:0")
            rec("Skip: the card goes at once", wait(lambda: first[0] not in shown(), 1), shown())
            rec("Skip: nothing answered", list(pp().get("answered") or []) == ans0, pp().get("answered"))
            rec("Skip: no red message", s.snapshot("home.photos.error") is None, s.snapshot("home.photos.error"))
            s.shot(f"{br}-224-after-skip")
            click("photos:menu") if "photos:menu" in tg() else None
            time.sleep(0.5)
            s.pg.keyboard.press("Escape")
            for t in ("photos:menu:view:albums",):
                if t in tg(): click(t); time.sleep(1.0)
            to_people()
            rec("Skip: the question is back after reopening People", first[0] in shown(), shown())
            s.shot(f"{br}-224-back")
            before = [tg().get("people:same-card:0"), tg().get("people:same-all")]
            s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
            rec("smoke: wheel scroll moves the list", [tg().get("people:same-card:0"), tg().get("people:same-all")] != before, before)
        except AssertionError as e:
            rec("run", False, e)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
