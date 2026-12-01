#!/usr/bin/env python3
# Last updated: 2026-12-01T21:47:13Z
"""Real-input check, card 170 side menu PR 1 of 7: the folder root is called "My files" everywhere;
"Starbase Drive" stays only as the product name (Drive's brand top left and the browser tab title).
Seed first (any folder will do): ~/.cache/starbase-venv/bin/python -I testing/seed.py --url <URL> --password adapassword --set dates --folder Holidays
Run: card170_my_files_words.py http://<host>:<port> --browser chromium|firefox [--folder ada/Holidays] [--theme dark|light]
Checks (every one reads the test hook; a missing field is a FAIL):
  Drive  1 first tree row is "My files";  2 after clicking a folder row, the crumbs start with "My files";
         3 clicking the first crumb (target drive:crumb:0) goes back to the top (crumbs == ["My files"]);
         4 no "Starbase Drive" in the tree labels or crumbs; the tab title is still "Starbase Drive".
  Photos 5 first tree row is "My files";  6 no "Starbase Drive" anywhere in the Photos snapshot.
Smoke: click a file (selected), type into Find a folder, wheel-scroll the file list (all asserted). Shots: card170w-<browser>-*.png."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]  # ship_and_run puts --remote first
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, theme, folder = a[0], opt("--browser", "chromium"), opt("--theme", "dark"), opt("--folder", "ada/Holidays")
    w = int(opt("--width", "1280"))
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        home = lambda: s.snapshot("home") or {}
        tree = lambda: home().get("tree") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
        labels = tree().get("labels") or []
        rec("1 Drive tree starts with My files", labels[:1] == ["My files"], labels[:4])
        row = f"drive:tree:row:{folder}"
        hit = [k for k in tg() if k == row or k.endswith(":" + folder)]
        rec("folder row present", bool(hit), [k for k in tg() if k.startswith("drive:tree:row:")][:8])
        if hit:
            s.click_text(hit[0]); time.sleep(3)
        crumbs = home().get("crumbs")
        rec("2 crumbs start with My files", isinstance(crumbs, list) and crumbs[:1] == ["My files"] and len(crumbs) > 1, crumbs)
        s.shot(f"card170w-{br}-drive-{w}-{theme}")
        # Smoke: click into the main content, type, wheel-scroll; each must take effect.
        items = sorted(k for k in tg() if k.startswith("item:"))
        rec("smoke: content items present", bool(items), items[:3])
        if items:
            s.click_text(items[0]); time.sleep(1)
            rec("smoke: click selected an item", (home().get("selected") or 0) >= 1, home().get("selected"))
            s.pg.keyboard.press("Escape"); time.sleep(0.5)
            r0 = tg().get(items[-1])
            s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            r1 = tg().get(items[-1])
            rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
        s.click_text("drive:tree:find"); s.pg.keyboard.type("Hol", delay=30); time.sleep(1)
        rec("smoke: typing reached Find a folder", tree().get("find") == "Hol", tree().get("find"))
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        rec("crumb link target present", "drive:crumb:0" in tg(), [k for k in tg() if k.startswith("drive:crumb")])
        s.click_text("drive:crumb:0"); time.sleep(2)
        rec("3 back at the top: crumbs == [My files]", home().get("crumbs") == ["My files"], home().get("crumbs"))
        words = json.dumps({"labels": tree().get("labels"), "crumbs": home().get("crumbs")})
        rec("4a no Starbase Drive in tree or crumbs", "Starbase Drive" not in words, words[:200])
        rec("4b tab title still the product name", s.pg.title() == "Starbase Drive", s.pg.title())
        s.hook("home:photos", on=True); time.sleep(2.5); s.hook("home:photos:enable"); time.sleep(5)
        ph = s.snapshot("home.photos") or {}
        pl = ((ph.get("tree") or {}).get("tree") or {}).get("labels") or []
        rec("5 Photos tree starts with My files", pl[:1] == ["My files"], pl[:4])
        rec("6 no Starbase Drive in the Photos snapshot", bool(ph) and "Starbase Drive" not in json.dumps(ph), "")
        s.shot(f"card170w-{br}-photos-{w}")
    print(("PASS" if res and all(res) else "FAIL") + f" {br}: {sum(res)}/{len(res)}", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
