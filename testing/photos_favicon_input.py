#!/usr/bin/env python3
# Last updated: 2026-11-30T19:52:06Z
"""Real-input check: each app's browser tab shows its CURRENT icon (fav PR; old Photos favicon bug).
Run:  photos_favicon_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]   (fresh profile each run)
Expects: Drive tab icon href = stardrive.svg?v=<8 hex>, Photos = starphotos.svg?v=...;
the ico link changes with it; each href fetches 200 and the bytes equal the plain (unversioned) file.
Screenshots: <browser>-fav-0-drive, -1-photos (LOOK at the tab: Photos space-card icon, not the old one)."""
import os, re, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pfav", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    links = "['tab_icon_svg','tab_icon_ico'].map(i => document.getElementById(i).getAttribute('href'))"
    same = "h => Promise.all([fetch(h), fetch(h.split('?')[0])].map(p => p.then(r => r.status == 200 ? r.text() : 'X' + r.status))).then(([a, b]) => a == b && !a.startsWith('X'))"
    def check(app, name):
        hs = S.pg.evaluate(links)
        ok = all(re.fullmatch(rf"{name}\.(svg|ico)\?v=[0-9a-f]{{8}}", h or "") for h in hs)
        rec(f"{app} tab icon hrefs", ok, str(hs))
        for h in hs: rec(f"{app} serves current {h}", S.pg.evaluate(same, h))
    S.open("drive"); time.sleep(2); check("drive", "stardrive"); S.shot(f"{br}-fav-0-drive")
    S.hook("home:photos", on=True); time.sleep(2.5); check("photos", "starphotos"); S.shot(f"{br}-fav-1-photos")
    S.open("drive"); time.sleep(2); check("drive again", "stardrive")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
