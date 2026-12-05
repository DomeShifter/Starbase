#!/usr/bin/env python3
# Last updated: 2026-12-05
"""Real-input check, card 270: a right-click menu always fits the window.
Usage: card270_menu_fits_input.py URL [--browser chromium|firefox] [--height 800|640] [--theme dark|light]
Seeds its own folder and files through the API (ada, server owner). Cases:
  1 right-click the file in the last visible row: the menu opens and lists "Move to bin" last;
  2 the visible menu area ("menu:area" target) sits inside the window;
  3 every row of the menu is reachable (rows below the visible area are wheel-scrolled in) and inside the window;
  4 click the last row ("Move to bin"): the file leaves the list; Ctrl+Z brings it back (undo);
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
        folder = s.unique("Menu fits")
        s.pg.evaluate("""async (f) => { await fetch('api/folders?path=ada&name=' + encodeURIComponent(f), {method: 'POST'});
            for (let i = 1; i <= 30; i++) await fetch('api/files?folder=' + encodeURIComponent('ada/' + f) + '&name=m' + String(i).padStart(2, '0') + '.txt&as_is=1',
                {method: 'POST', headers: {'Content-Type': 'application/octet-stream'}, body: 'x'}); }""", folder)
        s.pg.reload(); time.sleep(4)
        s.click_text(f"item:{folder}"); time.sleep(0.5)
        s.pg.keyboard.press("Enter"); time.sleep(3)  # open the folder
        items = sorted(k for k in tg() if k.startswith("item:m"))
        rec("seed: files listed", len(items) >= 5, items[:3])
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
        t = tg(); win_h = s.pg.evaluate("innerHeight")
        low = max((k for k in t if k.startswith("item:m") and t[k][1] < win_h - 20), key=lambda k: t[k][1])
        name = low[len("item:"):]
        s.right_click_xy(*t[low]); time.sleep(1.5)
        menu = home().get("menu") or []; labels = [m["label"] for m in menu]
        rec("1 menu open, Move to bin is its last row", bool(labels) and labels[-1] == "Move to bin" and "menu:area" in tg(), labels)
        s.shot(f"card270-menu-{br}-{h}-{theme}")
        sizes = lambda: (s.snapshot("target_sizes") or {}).get("menu:area")
        area, sz = tg().get("menu:area"), sizes()
        ok = bool(area and sz) and area[1] - sz[1] / 2 >= -1 and area[1] + sz[1] / 2 <= win_h + 1
        rec("2 visible menu inside the window", ok, [area, sz, win_h])
        reach_ok, why = True, []
        for lab in labels:
            for _ in range(12):
                menu = {m["label"]: m["rect"] for m in (home().get("menu") or [])}
                ar, az = tg().get("menu:area"), sizes()
                y0, y1 = ar[1] - az[1] / 2, ar[1] + az[1] / 2
                cy = (menu[lab][1] + menu[lab][3]) / 2
                if y0 + 2 <= cy <= y1 - 2 and 0 <= cy <= win_h: break
                s.pg.mouse.move(ar[0], ar[1]); s.pg.mouse.wheel(0, 150 if cy > y1 else -150); time.sleep(0.5)
            else:
                reach_ok = False; why.append(lab)
        rec("3 every row reachable", reach_ok, why)
        menu = {m["label"]: m["rect"] for m in (home().get("menu") or [])}
        r = menu["Move to bin"]
        s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(2.5)
        rec("4 Move to bin clicked: file left the list", f"item:{name}" not in tg(), name)
        s.pg.keyboard.press("Control+z"); time.sleep(3)
        rec("4 undo brings it back", f"item:{name}" in tg(), name)
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/v270")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c270-{os.getpid()}", pyname="p.py", shots_to=d))
