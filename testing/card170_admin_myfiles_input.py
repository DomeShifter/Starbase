#!/usr/bin/env python3
# Last updated: 2026-12-02T08:41:02Z
"""Card 170 (c170x2): James (owner/admin) could not see "My files" in Drive on production.
Reproduces his setup on a seeded test server (card170_seed.py: ada = owner/admin, bob shares 12 folders with her)
plus one ADDED folder ("Other Files", a server mount on prod: shown in the browser via extra_folders, the test
container cannot mount). #441 verify: NO my_files_library injection; the server's own reply decides. Before running,
write ada's OLD version-1 lists into the test store (.starsheets/people/ada.json "library_paths":
{"drive":[{"id":"main","path":"ada"},{"id":"d1","path":"ada/starbase-mounts/Other Files","label":"Other Files"}],
"photos":[{"id":"main","path":"ada"}]}) and a board file ada/Plan.kanban. Also checks: Kanban home lists the board
(a kanban:open:* row), Photos count printed (compare before/after).
Checks, Chromium + Firefox, 1280x720 and the 640x480 drawer: the My files row exists, is FIRST among the folder rows,
and is inside the visible window without scrolling; a click on it opens My files. Smoke: types into Find a folder,
wheel-scrolls the side menu. Missing data = FAIL.
Local: card170_admin_myfiles_input.py URL OUTDIR [chromium|firefox]  (ships itself to CT105, pulls shots to OUTDIR)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui
from starbase_ui import Session

ADDED = "ada/starbase-mounts/Other Files"
fails = []


def check(ok, msg):
    print(("ok   " if ok else "FAIL ") + msg)
    if not ok:
        fails.append(msg)


def inject(route):
    if "folder=" in route.request.url:
        return route.continue_()
    r = route.fetch(); body = r.json()
    if "space" in body:
        body["extra_folders"] = (body.get("extra_folders") or []) + [ADDED]
    route.fulfill(response=r, json=body)


def run(base, br):
    with Session(br, base=base, theme="light") as s:
        s.sign_in("ada")
        s.pg.route("**/api/files*", inject)
        for w, h in ((1280, 720), (960, 720), (640, 480)):
            s.pg.set_viewport_size({"width": w, "height": h})
            s.open("drive"); time.sleep(5)
            for _ in range(10):  # first frames may not have drawn the tree yet
                if "drive:tree:row:m:ada" in (s.snapshot("targets") or {}) or w < 900:
                    break
                time.sleep(1)
            tg = s.snapshot("targets") or {}
            if w < 900:
                if "drive:menu" not in tg:
                    check(False, f"{br} {w}: no drive:menu button target"); continue
                s.click_xy(*tg["drive:menu"][:2]); time.sleep(1.5)
                tg = s.snapshot("targets") or {}
            t = s.snapshot("home.tree") or {}
            rows = t.get("rows")
            if not rows:
                check(False, f"{br} {w}: home.tree has no rows (keys {sorted(t)})"); continue
            labels = t.get("labels") or []
            print(f"{br} {w}: first rows {rows[:5]} labels {labels[:5]} more_below={t.get('more_below')}")
            check(any(r == "x:" + ADDED for r in rows), f"{br} {w}: the added folder row is in the tree")
            check(rows[0] == "m:ada", f"{br} {w}: My files is the first folder row (first = {rows[0]})")
            key = "drive:tree:row:m:ada"
            pos = tg.get(key)
            check(pos is not None, f"{br} {w}: My files row is drawn (target {key})")
            if pos:
                check(0 <= pos[1] <= h, f"{br} {w}: My files row is on screen without scrolling (y={pos[1]:.0f}, window {h})")
                s.shot(f"{br}-{w}-menu")
                s.click_xy(*pos[:2]); time.sleep(2)
                sel = (s.snapshot("home.tree") or {}).get("selected")
                check(sel == "m:ada", f"{br} {w}: a click opens My files (selected {sel!r})")
            if w >= 900:  # smoke: type into Find, wheel the side menu
                tg = s.snapshot("targets") or {}
                f = tg.get("drive:tree:find")
                check(f is not None, f"{br} {w}: Find a folder box drawn")
                if f:
                    s.click_xy(*f[:2]); s.pg.keyboard.type("Bob", delay=60); time.sleep(1)
                    check((s.snapshot("home.tree") or {}).get("find") == "Bob", f"{br} {w}: typing reaches Find a folder")
                    s.key("Escape")
                    y0 = (s.snapshot("targets") or {}).get(key, [0, 0])[1]
                    s.pg.mouse.move(120, 400); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
                    y1 = (s.snapshot("targets") or {}).get(key, [0, y0])[1]
                    check(y1 != y0, f"{br} {w}: wheel scrolls the side menu (My files row y {y0:.0f} -> {y1:.0f})")
        s.pg.set_viewport_size({"width": 1280, "height": 720})
        s.open("drive"); time.sleep(4)
        tg = s.snapshot("targets") or {}
        if "workspace:apps" not in tg:
            check(False, f"{br}: no workspace:apps target")
        else:
            s.click_xy(*tg["workspace:apps"][:2]); time.sleep(1.5)
            tg = s.snapshot("targets") or {}
            if "apps:kanban" not in tg:
                check(False, f"{br}: no apps:kanban target")
            else:
                s.click_xy(*tg["apps:kanban"][:2]); time.sleep(4)
                rows = [k for k in (s.snapshot("targets") or {}) if k.startswith("kanban:open:")]
                print(f"{br} kanban rows {rows}")
                check(len(rows) >= 1, f"{br}: Kanban home lists the board ({len(rows)} rows)")
                s.shot(f"{br}-1280-kanban")
        s.open("drive", tab="photos"); time.sleep(6)
        n = s.snapshot("home.photos.count")
        print(f"{br} photos count {n}")
        check(isinstance(n, int) and n > 0, f"{br}: Photos shows pictures (count {n})")
        s.shot(f"{br}-1280-photos")
        s.pg.unroute("**/api/files*")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    if "--remote" not in sys.argv:
        sys.exit(starbase_ui.ship_and_run(os.path.abspath(__file__), [a[0]] + a[2:], f"/tmp/c170x2-shots-{os.getpid()}", shots_to=a[1]))
    brs = [x for x in a[1:] if x in ("chromium", "firefox")] or ["chromium", "firefox"]
    for br in brs:
        try:
            run(a[0], br)
        except Exception as e:  # noqa: BLE001
            check(False, f"{br}: crashed: {e!r}")
    print("RESULT " + ("PASS" if not fails else f"FAIL ({len(fails)})"))
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
