#!/usr/bin/env python3
# Last updated: 2026-12-02T13:22:52Z
"""Real-input check of card 182 step 5 (select several + Merge into one; Select faces), as the FAMILY account bob. NOT run by the build helper.
Usage: card182_select_input.py URL [--browser chromium|firefox] [--widths 1280,640] [--mock MOCKUP.html] (seed first as for card182_people_merge_input.py).
Per width: Drive > Photos > People. Select (people:select) -> many.on, tick circles on every card, bar people:select-bar
reads "0 selected"; tick person:0 (named) + the first two Not named yet cards -> many.count 3, Merge into one
(people:select-merge) enabled -> dialog "Merge 3 into one person?" with "Keep the name" radios (people:keep:0 = the
named one, picked); Merge (people:many-go) -> entry count drops by 2, message bar "Merged 3 into <name> · Undo";
Undo (message-bar:action) -> "Merge undone", count back. Select again -> Escape -> many.on false.
Person page: open person:0 -> Select faces (people:select-faces) -> bar people:faces-bar "0 faces selected";
tick face:0 -> "1 face selected"; Not <name> (people:remove-selected) -> Remove? dialog -> Cancel (people:remove-cancel);
Cancel (people:select-cancel) -> picking false.
Smoke: wheel-scroll the list (a card moves), type in the name box (Add a name + Zq, Escape).
--mock: frames 6.1 6.2 6.3 2.3. Shots <browser>-<w>-{select,ticked,dialog,merged,undone,faces}. Exit 1 on FAIL."""
import os, sys, time

FRAMES = ("6.1", "6.2", "6.3", "2.3")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    widths = [int(x) for x in a[a.index("--widths") + 1].split(",")] if "--widths" in a else [1280, 640]
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with Session(br, base=base, theme="dark") as s:
        if os.path.exists("mock.html"):
            s.pg.set_viewport_size({"width": 1600, "height": 1000})
            s.pg.goto("file://" + os.path.abspath("mock.html")); time.sleep(2)
            for f in FRAMES:
                n, k = (int(x) for x in f.split("."))
                loc = s.pg.locator(".frames").nth(n - 1).locator("figure").nth(k - 1).locator(".app").first
                loc.screenshot(path=f"shots/mock-{f}.png")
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
        for w in widths:
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            try:
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)
                if "people:meta" not in tg():  # People data can be loaded while another view shows
                    if "photos:menu:view:people" not in tg() and "photos:menu" in tg(): click("photos:menu"); time.sleep(2)  # < 760: the Menu is a drawer
                    click("photos:menu:view:people")
                    wait(lambda: "photos:menu:drawer" not in tg(), 3)
                    if "photos:menu:drawer" in tg(): s.pg.keyboard.press("Escape"); wait(lambda: "photos:menu:drawer" not in tg(), 5)  # 640: the drawer stays open after a view pick (not this card)
                    if "photos:menu:drawer" in tg(): s.shot(f"{br}-{w}-drawer-stuck"); raise AssertionError("the Menu drawer is still open after picking People and Escape")
                wait(lambda: count() > 2 and "people:select" in tg(), 15)
                rec(f"{w} People list open (3+ entries)", count() > 2, f"count {count()} targets {sorted(k for k in tg() if k.startswith(('people', 'photos:menu')))[:12]}")
                shot = lambda k: s.shot(f"{br}-{w}-{k}")
                many = lambda: pp().get("many") or {}
                before = count()
                click("people:select"); wait(lambda: many().get("on"))
                t = tg(); shot("select")
                rec(f"{w} select mode", many().get("on") and "people:select-bar" in t and "people:tick:0" in t, many())
                rec(f"{w} no Same person? while choosing", "people:same-heading" not in t)
                named = len(pp().get("named") or [])
                for k in (0, named, named + 1):
                    click(f"people:tick:{k}")
                wait(lambda: many().get("count") == 3); shot("ticked")
                rec(f"{w} three ticked", many().get("count") == 3, many())
                click("people:select-merge"); wait(lambda: many().get("dialog"))
                shot("dialog")
                rec(f"{w} keep dialog", many().get("dialog") and many().get("keep") == 0 and "people:keep:0" in tg(), many())
                click("people:many-go")
                rec(f"{w} merged", wait(lambda: count() == before - 2, 15) and "Merged 3" in (mg().get("note") or ""), (count(), before, mg().get("note")))
                shot("merged")
                click("message-bar:action")
                rec(f"{w} undo", wait(lambda: count() == before, 15) and mg().get("note") == "Merge undone", (count(), mg().get("note")))
                shot("undone")
                click("people:select"); s.pg.keyboard.press("Escape"); time.sleep(0.8)
                rec(f"{w} Escape leaves select mode", not many().get("on"), many())
                r = tg().get("person:1") or tg().get("person:0")
                s.pg.mouse.move(r[0], r[1]); s.pg.mouse.wheel(0, 400); time.sleep(0.8)
                rec(f"{w} wheel scrolls", (tg().get("person:1") or tg().get("person:0"))[1] != r[1])
                s.pg.mouse.wheel(0, -2000); time.sleep(0.8)
                click("person:0"); wait(lambda: "people:select-faces" in tg(), 10)
                click("people:select-faces"); wait(lambda: pp().get("picking"))
                rec(f"{w} faces bar", "people:faces-bar" in tg(), pp().get("picking"))
                click("face:0"); time.sleep(0.5); shot("faces")
                rec(f"{w} one face ticked", len(pp().get("selected") or []) == 1, pp().get("selected"))
                click("people:remove-selected")
                rec(f"{w} Not asks first", pp().get("confirm") == 1, pp().get("confirm"))
                click("people:remove-cancel"); click("people:select-cancel")
                rec(f"{w} cancel faces", not pp().get("picking") and not pp().get("selected"))
                click("people:back"); time.sleep(1.5)
                click("people:name:%d" % named); s.pg.keyboard.type("Zq"); time.sleep(0.5)
                rec(f"{w} typing", "Zq" in str((pp().get("naming") or {})), pp().get("naming"))
                s.pg.keyboard.press("Escape")
            except Exception as e:
                rec(f"{w} run", False, e)
    print("ALL PASS" if all(res) and res else "FAILED")
    sys.exit(0 if all(res) and res else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        argv, extra = sys.argv[1:], {}
        if "--mock" in argv:
            i = argv.index("--mock"); extra["mock.html"] = open(os.path.expanduser(argv[i + 1]), "rb").read(); del argv[i:i + 2]
        d = os.path.expanduser("~/.cache/starbase-shots/v451")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), argv, f"/tmp/v451-{os.getpid()}", pyname="p.py", extra=extra, shots_to=d))
