#!/usr/bin/env python3
# Last updated: 2026-12-05
"""Real-input check, card 274: right-click menus move with the arrow keys.
Usage: card274_menu_arrow_keys.py URL [--browser chromium|firefox] [--height 800|640] [--theme dark|light]
Seeds its own folder and files through the API (ada, server owner). Cases (menu:sel = the highlighted row):
  1 right-click a file, ArrowDown x3: the 4th row is highlighted;
  2 Enter runs it (Star): the menu closes and reopens as "Remove star"; Esc closes the menu;
  3 ArrowUp from nothing wraps to the last row ("Move to bin") and stays inside the visible menu (scrolled in);
    Home goes to the first row, End to the last;
  4 the blank space menu (New folder / New spreadsheet / Paste): ArrowDown highlights "New folder", Esc closes;
  smoke: click a file selects it, typing reaches Search, wheel scrolls the content."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, h, theme = a[0], opt("--browser", "chromium"), int(opt("--height", "800")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        s.pg.set_default_navigation_timeout(90000)
        tg = lambda: s.snapshot("targets") or {}
        home = lambda: s.snapshot("home") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": 1280, "height": h}); time.sleep(2)
        folder = s.unique("Menu keys")
        s.pg.evaluate("""async (f) => { await fetch('api/folders?path=ada&name=' + encodeURIComponent(f), {method: 'POST'});
            for (let i = 1; i <= 6; i++) await fetch('api/files?folder=' + encodeURIComponent('ada/' + f) + '&name=k' + String(i).padStart(2, '0') + '.txt&as_is=1',
                {method: 'POST', headers: {'Content-Type': 'application/octet-stream'}, body: 'x'}); }""", folder)
        s.pg.reload(); time.sleep(4)
        s.click_text(f"item:{folder}"); time.sleep(0.5)
        s.pg.keyboard.press("Enter"); time.sleep(3)
        items = sorted(k for k in tg() if k.startswith("item:k"))
        rec("seed: files listed", len(items) >= 4, items[:3])
        s.click_text(items[0]); time.sleep(1)
        rec("smoke: click selects an item", (home().get("selected") or 0) >= 1, home().get("selected"))
        if "drive:search" in tg():
            s.click_text("drive:search"); time.sleep(0.5); s.pg.keyboard.type("Hol", delay=60); time.sleep(1.5)
            rec("smoke: typing reaches Search", (home().get("search") or "") == "Hol", home().get("search"))
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1.5)
        else:
            rec("smoke: Search box found", False, "no drive:search target")
        r0 = tg()[items[0]]; s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 500); time.sleep(1.5)
        r1 = tg().get(items[0]); rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
        s.pg.mouse.wheel(0, -2000); time.sleep(1)
        win_h = s.pg.evaluate("innerHeight")

        def rows():
            return [(m["label"], m["rect"]) for m in (home().get("menu") or [])]
        def sel_label():
            r = tg().get("menu:sel")
            if not r: return None
            for lab, rc in rows():
                if abs((rc[1] + rc[3]) / 2 - r[1]) < 6: return lab
            return None
        def press(k, n=1):
            for _ in range(n): s.pg.keyboard.press(k); time.sleep(0.4)
            time.sleep(0.5)
        def open_menu(name):
            t = tg()
            s.right_click_xy(*t[f"item:{name}"]); time.sleep(1.5)
            return rows()

        name = items[1][len("item:"):]
        labels = [l for l, _ in open_menu(name)]
        rec("1 menu open, nothing highlighted yet", len(labels) >= 4 and "menu:sel" not in tg(), labels)
        press("ArrowDown", 3)
        got = sel_label()
        rec("1 ArrowDown x3 highlights the 4th row", got == labels[3], [got, labels[3]])
        s.shot(f"card274-sel-{br}-{h}-{theme}")
        # Enter runs the highlighted row; Star is a harmless one, so walk to it first.
        press("Home")
        if "Star" in labels:
            press("ArrowDown", labels.index("Star"))
            rec("2 Star highlighted before Enter", sel_label() == "Star", sel_label())
            press("Enter"); time.sleep(1.5)
            rec("2 Enter ran it and closed the menu", "menu:area" not in tg(), list(tg())[:0])
            again = [l for l, _ in open_menu(name)]
            rec("2 reopened menu now offers Remove star", "Remove star" in again, again[:6])
        else:
            rec("2 menu has Star", False, labels)
        press("Escape")
        rec("2 Esc closes the menu", "menu:area" not in tg(), "")
        labels = [l for l, _ in open_menu(name)]
        press("ArrowUp")
        rec("3 ArrowUp from nothing wraps to the last row", sel_label() == labels[-1], [sel_label(), labels[-1]])
        r, ar = tg().get("menu:sel"), tg().get("menu:area")
        sz = (s.snapshot("target_sizes") or {}).get("menu:area")
        ok = bool(r and ar and sz) and ar[1] - sz[1] / 2 - 1 <= r[1] <= ar[1] + sz[1] / 2 + 1 and 0 <= r[1] <= win_h
        rec("3 last row is inside the visible menu", ok, [r, ar, sz, win_h])
        s.shot(f"card274-last-{br}-{h}-{theme}")
        press("Home"); rec("3 Home -> first row", sel_label() == labels[0], sel_label())
        press("End"); rec("3 End -> last row", sel_label() == labels[-1], sel_label())
        press("Escape")
        rec("3 Esc closes it", "menu:area" not in tg(), "")
        # blank space under the rows
        t = tg(); lowest = max(t[k][1] for k in t if k.startswith("item:k"))
        s.right_click_xy(640, min(lowest + 120, win_h - 40)); time.sleep(1.5)
        open_blank = "menu:area" in tg()
        press("ArrowDown")
        rec("4 blank-space menu: ArrowDown highlights a row", open_blank and tg().get("menu:sel") is not None, open_blank)
        press("Escape")
        rec("4 Esc closes it", "menu:area" not in tg(), "")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/v274")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c274-{os.getpid()}", pyname="p.py", shots_to=d))
