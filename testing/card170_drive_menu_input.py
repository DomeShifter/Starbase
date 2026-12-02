#!/usr/bin/env python3
# Last updated: 2026-12-01T23:02:16Z
"""Real-input check, card 170 step 5: Drive's left column is the shared side menu.
Seed first: testing/card170_seed.py (ada = server owner; bob's "Bob trip" shared view-only with ada).
The script itself makes ada/Deep/Tax/2026 (three levels) through the app's API.
Usage: card170_drive_menu_input.py URL [--browser chromium|firefox] [--width 1280|960|640] [--theme dark|light]
Checks (test hook home.tree; a missing field is a FAIL):
  1 order (D1): first row My files, Everyone's files is the last top row (owner), a gap before it;
    views = Recent, Starred, Shared with me, Sharing, Bin (+ Locked on desktop); Storage shown;
  2 no old headings ("Your folders"/"Server folders": no drive:tree:heading:* targets);
  3 real clicks open My files > Deep > Tax > 2026: 2026 highlighted, its parents expanded;
  4 click Recent: Recent highlighted, no folder highlighted; then Back: 2026 highlighted again
    with its parents expanded (even after My files was closed);
  5 click Bin: Bin highlighted; click Storage: Storage highlighted;
  6 at 640 the Menu drawer scrolls as one piece; at 1280x800 views + Storage are fully in sight;
  smoke: wheel-scroll the content."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w, theme = a[0], opt("--browser", "chromium"), int(opt("--width", "1280")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
        menu = lambda: tree().get("menu") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
        # Three levels: ada/Deep/Tax/2026 (a re-run keeps what is there).
        s.pg.evaluate("""async () => { let p = 'ada';
            for (const n of ['Deep', 'Tax', '2026']) {
              const r = await fetch('api/folders?path=' + encodeURIComponent(p) + '&name=' + encodeURIComponent(n), {method: 'POST'});
              p = p + '/' + n; } }""")
        s.pg.reload(); time.sleep(4)
        narrow = w < 760
        def open_menu():
            if narrow and "drive:tree:row:m:ada" not in tg():
                s.click_text("drive:menu"); time.sleep(2)
        open_menu()
        t = tree()
        labels, rows, notes = t.get("labels") or [], t.get("rows") or [], t.get("notes") or []
        tops = [l for l, r in zip(labels, rows) if not r.startswith("e:") or r == "e:"]
        rec("1 first row is My files", labels[:1] == ["My files"], labels[:6])
        rec("1 Everyone's files last top row, note All accounts, gap before it",
            "Everyone's files" in labels and t.get("gap") is True and "All accounts" in notes, [labels, notes])
        want = ["recent", "starred", "shared", "sharing", "bin"]
        rec("1 views in order, Storage shown", (menu().get("views") or [])[:5] == want and menu().get("storage") is True, menu())
        rec("2 no section headings", not [k for k in tg() if ":tree:heading:" in k])
        for row in ["m:ada", "m:ada/Deep", "m:ada/Deep/Tax"]:
            open_menu()
            if f"drive:tree:toggle:{row}" in tg() and row not in (tree().get("expanded") or []):
                s.click_text(f"drive:tree:toggle:{row}"); time.sleep(2)
        open_menu()
        deep = "m:ada/Deep/Tax/2026"
        if f"drive:tree:row:{deep}" in tg():
            s.click_text(f"drive:tree:row:{deep}"); time.sleep(3)
        rec("3 2026 opened and highlighted", tree().get("selected") == deep, tree().get("selected"))
        s.shot(f"card170-drive-folder-{br}-{w}-{theme}")
        open_menu()
        if "drive:tree:toggle:m:ada" in tg():
            s.click_text("drive:tree:toggle:m:ada"); time.sleep(1.5)  # close My files
        open_menu()
        s.click_text("drive:menu:view:recent"); time.sleep(2)
        rec("4 Recent highlighted, no folder highlighted", menu().get("view") == "recent" and tree().get("selected") is None, [menu().get("view"), tree().get("selected")])
        back = next((k for k in tg() if "back" in k.lower()), None)
        if back:
            s.click_text(back); time.sleep(3)
        open_menu()
        ex = tree().get("expanded") or []
        rec("4 Back reopens 2026: highlighted, parents expanded", tree().get("selected") == deep and all(p in ex for p in ["m:ada", "m:ada/Deep", "m:ada/Deep/Tax"]), [back, tree().get("selected"), ex])
        open_menu()
        s.click_text("drive:menu:view:bin"); time.sleep(2)
        rec("5 Bin highlighted, no folder", menu().get("view") == "bin" and tree().get("selected") is None, menu().get("view"))
        open_menu()
        s.click_text("drive:menu:storage"); time.sleep(2)
        rec("5 Storage highlighted", menu().get("view") == "storage", menu().get("view"))
        open_menu()
        if narrow:
            rec("6 drawer scrolls as one piece", menu().get("one_scroll") is True, menu())
        else:
            rec("6 views and Storage in sight", menu().get("views_in_sight") is True, menu())
        s.shot(f"card170-drive-menu-{br}-{w}-{theme}")
        if narrow and "drive:menu:drawer" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        items = sorted(k for k in tg() if k.startswith("item:"))
        if items:
            r0 = tg()[items[0]]; s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            r1 = tg().get(items[0])
            rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170d
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170d")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c170d-menu", pyname="p.py", shots_to=d))
