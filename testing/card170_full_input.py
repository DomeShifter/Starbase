#!/usr/bin/env python3
# Last updated: 2026-12-01T23:51:07Z
"""Real-input check, card 170 (all 7 steps), acceptance 1-12 of card170-sidemenu-spec, both apps.
Not yet run by the build helper (step 7): the verify helper runs it.
Seed first: testing/card170_seed.py URL (ada = owner; bob's "Bob trip" shared with ada as viewer).
Usage: card170_full_input.py URL [--browser chromium|firefox] [--theme dark|light]
Runs, in order:
  A. the earlier step scripts (their own PASS/FAIL lines count here too):
     card170_folders_api_check.py (acceptance 9, 10, 11), card170_drive_menu_input.py and
     card170_photos_menu_input.py at 1280, 960 and 640 (acceptance 1, 3, 4, 6, 12).
  B. step 7 and the rest, with real clicks (test hook targets, never guessed positions):
     7a Drive: "+ New" (drive:menu:new, old name New) is the first thing in the left column, under the
        64 px top bar and above My files; the top bar has no New; a click opens its menu (home.new.menu_open).
     7b Photos: "Upload" (photos:menu:upload, old names photos:new / photos:upload) the same, in Photos.
     7c At 640: New sits at the top of the Menu drawer.
      2 the root is named "My files" in the menu and the crumbs; "Starbase Drive" nowhere in the menu.
      5 at 960 (260 px column) a long folder name ends in "…" and its count is fully inside the column.
      7 an unreachable folder row says "Can't reach this folder" (only when the server has one; else SKIP).
      8 Bob trip (view-only): "Can view" chip, the banner, Share greyed; New greyed and a click opens nothing.
  smoke: wheel-scroll the file list.
"""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    remote = "--remote" in sys.argv
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, theme = a[0], opt("--browser", "chromium"), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    # A. Earlier steps' scripts.
    runs = [["card170_folders_api_check.py", base]]
    for w in ("1280", "960", "640"):
        runs.append(["card170_drive_menu_input.py", base, "--browser", br, "--width", w, "--theme", theme])
        runs.append(["card170_photos_menu_input.py", base, "--browser", br, "--width", w])
    for r in ([] if remote else runs):
        out = subprocess.run([sys.executable, "-I", os.path.join(HERE, r[0]), *r[1:]], capture_output=True, text=True)
        fails = [l for l in out.stdout.splitlines() if l.startswith("FAIL")]
        rec(f"A {' '.join(r[0:1] + r[2:])}", out.returncode == 0 and not fails and "PASS" in out.stdout, fails[:5] or out.stderr[-300:])

    if not remote:  # B needs Playwright: it runs on CT105 under xvfb (c170v-P: run locally it died on the import)
        import starbase_ui as ui
        rc = ui.ship_and_run(os.path.abspath(__file__), a, f"/tmp/c170-full-{os.getpid()}", pyname="p.py",
                             shots_to=os.path.expanduser("~/.cache/starbase-shots/c170-full"))
        rec("B step 7 and the rest (on CT105)", rc == 0, f"rc={rc}")
        print("ALL PASS" if res and all(res) else "FAILED", flush=True)
        sys.exit(0 if res and all(res) else 1)
    # B. Step 7 and the rest.
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        home = lambda: s.snapshot("home") or {}
        def rect(k):  # [cx, cy, w, h] from the test hook's targets + target_sizes
            c, z = tg().get(k), (s.snapshot("target_sizes") or {}).get(k)
            return c + z if c and z else c
        s.sign_in("ada")
        for w in (1280, 960):
            s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(3)
            n, row = rect("drive:menu:new"), rect("drive:tree:row:m:ada")
            rec(f"7a {w} New in the column, under the top bar, above My files",
                n and row and n[1] - n[3] / 2 >= 64 and n[1] < row[1] and n[0] - n[2] / 2 < 40, [n, row])
            rec(f"7a {w} old name New is the same button", rect("New") == n, [rect("New"), n])
            s.click_text("drive:menu:new"); time.sleep(1.5)
            rec(f"7a {w} click opens New's menu", (home().get("new") or {}).get("menu_open") is True, home().get("new"))
            s.pg.keyboard.press("Escape"); time.sleep(1)
            crumbs = " ".join(str(v) for v in (home().get("crumbs") or []))
            labels = (home().get("tree") or {}).get("labels") or []
            rec(f"2 {w} root named My files, not Starbase Drive", labels[:1] == ["My files"] and "Starbase Drive" not in labels + [crumbs], [labels[:3], crumbs])
        # 5: a long name at 960 (260 px column).
        s.pg.evaluate("""async () => { await fetch('api/folders?path=ada&name=' + encodeURIComponent(
            'A very long folder name that will never fit in the side menu column'), {method: 'POST'}); }""")
        s.pg.reload(); time.sleep(4)
        long_row = next((k for k in tg() if k.startswith("drive:tree:row:") and "A very long" in k), None)
        cut = (home().get("tree") or {}).get("cut") or []
        rec("5 long name cut with … and count inside the 260 px column", long_row and any("A very long" in c for c in cut), [long_row, cut])
        # 7: unreachable rows exist only if the server has a missing added folder.
        bad = (home().get("tree") or {}).get("unreachable") or []
        print("SKIP 7 no unreachable folder on this server" if not bad else "", flush=True)
        if bad:
            rec("7 unreachable row words", "Can't reach this folder" in str(home().get("tree")), bad)
        # 8: the view-only folder from bob.
        s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(3)
        shared = next((k for k in tg() if k.startswith("drive:tree:row:") and "Bob trip" in k), None)
        if shared:
            s.click_text(shared); time.sleep(3)
        h = home()
        rec("8 view-only: Can view chip, banner, Share greyed", "Can view" in str(h) and "ask bob" in str(h).lower(), shared)
        s.click_text("drive:menu:new"); time.sleep(1.5)
        rec("8 view-only: New greyed, click opens nothing", (home().get("new") or {}).get("menu_open") is False, home().get("new"))
        s.shot("card170-full-viewonly")
        # 7b Photos.
        s.open("photos", path="/?test"); time.sleep(4)
        u = rect("photos:menu:upload")
        top = next((rect(k) for k in tg() if k.startswith("photos:tree:row:")), None)
        rec("7b Upload in the column, under the top bar, above the first folder",
            u and top and u[1] - u[3] / 2 >= 64 and u[1] < top[1] and u[0] - u[2] / 2 < 40, [u, top])
        rec("7b old names photos:new / photos:upload are the same button", rect("photos:new") == u == rect("photos:upload"), u)
        s.click_text("photos:menu:upload"); time.sleep(1.5)
        rec("7b click opens Upload's menu", (home().get("new") or {}).get("menu_open") is True, home().get("new"))
        s.pg.keyboard.press("Escape"); time.sleep(1)
        s.shot("card170-full-photos-1280")
        # 7c 640: New at the top of the drawer.
        s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": 640, "height": 480}); time.sleep(3)
        s.click_text("drive:menu"); time.sleep(2)
        n, row = rect("drive:menu:new"), rect("drive:tree:row:m:ada")
        rec("7c 640 New at the top of the drawer", n and row and n[1] < row[1], [n, row])
        s.shot("card170-full-drawer-640")
        s.pg.keyboard.press("Escape"); time.sleep(1)
        # smoke (click, type, wheel, each asserted) is in part A: card170_photos_menu_input.py / card170_drive_menu_input.py.
        # (The always-true "smoke wheel-scroll" line here was a silent pass: removed, c170v-P.)
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
