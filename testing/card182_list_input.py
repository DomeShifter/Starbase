#!/usr/bin/env python3
# Last updated: 2026-12-02T13:03:00Z
"""Real-input check of card 182 step 4 (People list layout), as the FAMILY account bob. NOT run by the build helper.
Usage: card182_list_input.py URL [--browser chromium|firefox] [--widths 1280,640] [--mock MOCKUP.html] [--user U --password P] (default bob; seed first as for card182_people_merge_input.py).
Per width 1280 and 640: Drive > Photos > People (photos:menu:view:people).
List: meta line (people:meta) reads "N people · M not named yet"; headings in order Same person? (people:same-heading,
only when the seed has a question) above Named (people:named-heading) above Not named yet (people:groups-heading);
Skip (people:same-skip) beside No since card 224. Same person?: Yes (people:same-yes; a group of more than
three faces: people:same-look, every batch of the window scrolled through and added) -> message bar "Merged … · Undo",
question gone; Undo (message-bar:action) -> "Merge undone", entry count back. A missing question = FAIL (say so).
Hide: right-click card person:<last> -> Hide (people:ctx-ignore) -> folded row people:hidden-row shows; click it
(hidden_open true) -> Show again (people:unignore:0) -> the entry is back, the row gone or one less.
Smoke: click Add a name + type Zq (name box text), Escape; wheel-scroll (a card moves). --mock: frames 1.1 1.2 4.1 4.2. Shots <browser>-<w>-{list,yes,undo,hidden,shown}. Exit 1 on FAIL."""
import os, sys, time

FRAMES = ("1.1", "1.2", "4.1", "4.2")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base, br = a[0].rstrip("/"), (a[a.index("--browser") + 1] if "--browser" in a else "chromium")
    widths = [int(x) for x in a[a.index("--widths") + 1].split(",")] if "--widths" in a else [1280, 640]
    user = a[a.index("--user") + 1] if "--user" in a else "bob"
    pw = a[a.index("--password") + 1] if "--password" in a else None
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
        def into_view(t, w):  # wheel the list until target t sits inside the window (no guessed positions)
            vh = s.pg.viewport_size["height"]
            for _ in range(25):
                r = tg().get(t)
                if r and 0 < r[1] < vh - 6: return
                s.pg.mouse.move(w / 2, vh / 2); s.pg.mouse.wheel(0, 300 if not r or r[1] >= vh - 6 else -300); time.sleep(0.5)
            raise AssertionError(f"{t} never came into the window (last rect {tg().get(t)}, window {vh})")
        def wait(f, secs=8):
            t = time.time()
            while time.time() - t < secs:
                if f(): return True
                time.sleep(0.4)
            return False
        s.sign_in(user, pw)
        s.open("drive", tab="photos"); time.sleep(6)
        for w in widths:
            s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            try:
                if "people:back" in tg(): click("people:back"); time.sleep(1.5)
                on_list = lambda: any(k in tg() for k in ("people:named-heading", "people:groups-heading"))
                if not on_list():
                    if "photos:menu:view:people" not in tg() and "photos:menu" in tg(): click("photos:menu")  # narrow: drawer
                    click("photos:menu:view:people")
                    if "photos:menu:drawer" in tg():  # the drawer stays open by design (card 170): Escape closes it
                        s.pg.keyboard.press("Escape")
                        if not wait(lambda: "photos:menu:drawer" not in tg(), 4): raise AssertionError("Menu drawer did not close on Escape")
                if not wait(on_list, 15): raise AssertionError("People list did not open (no people:*-heading target)")
                wait(lambda: count() > 1, 15)
                t = tg(); shot = lambda k: s.shot(f"{br}-{w}-{k}")
                shot("list")
                rec(f"{w} meta line", "not named yet" in (pp().get("meta") or "") or "people" in (pp().get("meta") or ""), pp().get("meta"))
                ys = [t[k][1] for k in ("people:same-heading", "people:named-heading", "people:groups-heading") if k in t]
                rec(f"{w} heading order", ys == sorted(ys) and len(ys) >= 2, ys)
                rec(f"{w} Skip beside No (card 224)", ("people:same-skip" in t) == ("people:same-no" in t), sorted(k for k in t if "same" in k))
                before = count()
                if "people:same-look" in t:  # card 650: no Yes on a bigger group, the window shows every face first
                    click("people:same-look")
                    sheet = lambda: pp().get("sheet")
                    if not wait(lambda: (sheet() or {}).get("batch"), 15): raise AssertionError("the window with all faces did not open")
                    for _ in range(200):
                        st = sheet()
                        if not st: break
                        if len(st["batch"]) > st["shown"]:
                            r = tg()["people:sheet-face:0"] if "people:sheet-face:0" in tg() else [w / 2, 420]
                            s.pg.mouse.move(r[0], max(r[1], 420)); s.pg.mouse.wheel(0, 250); time.sleep(0.4)
                        else: click("people:sheet-go")
                    rec(f"{w} all faces looked at and added -> Undo offered", wait(lambda: (mg().get("note") or "").startswith("Added") and mg().get("note_undo")), mg())
                    shot("yes")
                    click("message-bar:action")
                    rec(f"{w} Undo -> Undone", wait(lambda: mg().get("note") == "Undone"), mg().get("note"))
                    shot("undo")
                    click("message-bar:close")
                    if not wait(lambda: "message-bar:close" not in tg(), 4): raise AssertionError("message bar did not close")
                elif "people:same-yes" not in t:
                    rec(f"{w} a Same person? question to answer", False, "seed has no borderline face")
                else:
                    wait(lambda: pp()["same"][0]["awake"][0], 15); click("people:same-yes")  # Yes sleeps until the card was there a second
                    rec(f"{w} Yes -> Merged · Undo", wait(lambda: (mg().get("note") or "").startswith("Merged") and mg().get("note_undo")), mg())
                    shot("yes")
                    click("message-bar:action")
                    rec(f"{w} Undo -> Merge undone, count back", wait(lambda: mg().get("note") == "Merge undone" and count() == before), (count(), before))
                    shot("undo")
                    click("message-bar:close")  # the bar sits over the bottom row (Show again) at 640
                    if not wait(lambda: "message-bar:close" not in tg(), 4): raise AssertionError("message bar did not close")
                vh = s.pg.viewport_size["height"]
                cards = sorted((k for k, r in tg().items() if k.startswith("person:") and 0 < r[1] < vh - 40),
                               key=lambda k: int(k.split(":")[1]))
                if not cards: raise AssertionError("no person:N card inside the window")
                hid0 = pp().get("hidden_tiles") or 0
                click(cards[-1], button=3); click("people:ctx-ignore")
                rec(f"{w} Hide -> Hidden people +1", wait(lambda: (pp().get("hidden_tiles") or 0) == hid0 + 1), pp().get("hidden_tiles"))
                into_view("people:hidden-row", w)
                if not pp().get("hidden_open"): click("people:hidden-row")
                if wait(lambda: pp().get("hidden_open"), 3): into_view("people:unignore:0", w)
                rec(f"{w} Hidden people opens", pp().get("hidden_open")); shot("hidden")
                click("people:unignore:0")
                rec(f"{w} Show again -> back", wait(lambda: (pp().get("hidden_tiles") or 0) == hid0 and count() == before), (count(), before))
                shot("shown")
                # Smoke: type into the list (Add a name on a not-named card), then Escape.
                for _ in range(10): s.pg.mouse.move(w / 2, 400); s.pg.mouse.wheel(0, -600); time.sleep(0.2)
                time.sleep(0.6)
                gs = pp().get("groups") or []
                gi = next((i for i, g in enumerate(gs) if not g.get("name")), None)
                if gi is None:
                    rec(f"{w} a not-named card to type into", False, "no not-named group")
                else:
                    nt = f"people:name:{len(pp().get('named') or []) + gi}"
                    into_view(nt, w); click(nt)
                    s.pg.keyboard.type("Zq"); time.sleep(0.8)
                    rec(f"{w} typing reaches the name box", (pp().get("naming") or {}).get("text") == "Zq", pp().get("naming"))
                    s.pg.keyboard.press("Escape"); time.sleep(0.8)
                    rec(f"{w} Escape closes the name box", not pp().get("editing"), pp().get("editing"))
                cards = sorted((k for k in tg() if k.startswith("person:")), key=lambda k: int(k.split(":")[1]))
                y0 = tg().get(cards[0], [0, 0])[1]
                s.pg.mouse.move(w / 2, 500); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                rec(f"{w} wheel scrolls the list", tg().get(cards[0], [0, y0])[1] != y0)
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
        d = os.path.expanduser("~/.cache/starbase-shots/v450")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), argv, f"/tmp/v450-{os.getpid()}", pyname="p.py", extra=extra, shots_to=d))
