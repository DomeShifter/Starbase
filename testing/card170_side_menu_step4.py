#!/usr/bin/env python3
# Last updated: 2026-12-01T21:32:05Z
"""Real-input check, card 170 side menu step 4 (shared rows; Drive/Photos still use the folder list
of #428 until steps 5/6). Seed first: testing/card170_seed.py (bob's "Bob trip" shared view-only with ada).
Usage: card170_side_menu_step4.py URL [--browser chromium|firefox] [--app drive|photos] [--width 1280]
Checks (test hook `tree`; a missing field is a FAIL):
  1 no "Your folders"/"Server folders" headings (no <p>:tree:heading:* targets);
  2 the first row is "My files"; the snapshot has notes/gap/unreachable/menu;
  3 Drive: bob's shared folder row says "From Bob · Can view";
  4 real clicks: open My files' arrow, click Holidays: it opens (selected); smoke: wheel-scroll the content."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, app, w = a[0], opt("--browser", "chromium"), opt("--app", "drive"), int(opt("--width", "1280"))
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        if app == "photos":
            tree = lambda: ((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}
        else:
            tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2)
        if app == "photos":
            s.hook("home:photos", on=True); time.sleep(2.5); s.hook("home:photos:enable"); time.sleep(5)
        if w < 760:  # narrow: the menu lives in the drawer
            s.click_text(f"{app}:menu"); time.sleep(2)
        t = tree()
        rec("1 no section headings", not [k for k in tg() if ":tree:heading:" in k], [k for k in tg() if ":tree:heading:" in k])
        labels, notes = t.get("labels") or [], t.get("notes")
        rec("2 first row is My files", labels[:1] == ["My files"], labels[:4])
        rec("2 snapshot has the side-menu fields", notes is not None and "gap" in t and "unreachable" in t and "menu" in t, json.dumps(t)[:200])
        if app == "drive":
            # The shared list carries no roles: the row learns "Can view" once the folder is read (opened).
            srow = next((k for k in tg() if k.startswith("drive:tree:row:s:")), None)
            if srow:
                s.click_text(srow); time.sleep(3)
            shared = [n for n in (tree().get("notes") or []) if n.startswith("From ")]
            chip = (tree().get("head") or {}).get("chip")
            # ada is the server owner: her rights beat a view-only share, so "Can view" shows only when the head says so too.
            ok = any(n.startswith("From Bob") and (n.endswith("· Can view") == (chip == "Can view")) for n in shared)
            rec("3 shared-with-me row says From Bob (+ Can view exactly when the folder is view-only)", ok, [shared, chip])
        pre = f"{app}:tree:row:"
        if w < 760 and not any(k.startswith(pre) for k in tg()):  # opening a folder closed the drawer
            s.click_text(f"{app}:menu"); time.sleep(2)
        first = next((k[len(pre):] for k in tg() if k.startswith(pre) and k[len(pre):] in (t.get("rows") or [])[:1]), None)
        if first and f"{app}:tree:toggle:{first}" in tg() and first not in (tree().get("expanded") or []):
            s.click_text(f"{app}:tree:toggle:{first}"); time.sleep(2)
        hol = next((k for k in tg() if k.startswith(pre) and k.endswith("/Holidays")), None)
        if hol:
            s.click_text(hol); time.sleep(3)
            rec("4 clicking Holidays in the tree opens it", tree().get("selected") == hol[len(pre):], tree().get("selected"))
        else:
            rec("4 Holidays row after opening My files", False, [k for k in tg() if k.startswith(pre)])
        if w < 760 and f"{app}:menu:drawer" in tg():
            s.pg.keyboard.press("Escape"); time.sleep(1)
        s.shot(f"card170-step4-{br}-{app}-{w}")
        items = sorted(k for k in tg() if k.startswith("item:") or k.startswith("photos:tile:"))
        if items:
            r0 = tg()[items[0]]; s.pg.mouse.move(r0[0] + 10, r0[1] + 10); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            r1 = tg().get(items[0])
            rec("smoke: wheel scrolled the content", r1 is None or r1[1] != r0[1], f"{r0[1]} -> {r1 and r1[1]}")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb; shots come back to ~/.cache/starbase-shots/s170m
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/s170m")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/s170m-step4", pyname="p.py", shots_to=d))
