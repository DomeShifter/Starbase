#!/usr/bin/env python3
# Last updated: 2026-12-01T00:00:00Z
"""Card 130 step E: ONE app switcher everywhere (written, not yet run: the verify helper runs it).
Run:  card130_switcher_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Expects, in EVERY app (drive, photos, sheets, docs, slides, kanban, notes): clicking the app's own logo (target
bar:logo) opens ONE panel (target bar:apps-panel) with 3x3 grid cells for all 7 apps (bar:app:<slug>), names
13 px bold, the current app tinted; Drive has no second grid and no quick logos / four-squares button
(no workspace:photos / workspace:drive targets). Picking another app switches to it.
Shots (stacked crops, light + dark): <browser>-c130e-<app>-switcher-light|dark. LOOK against
~/.cache/mockups/card130-switcher-settings/switcher-drive-1280-light-zoom.png and switcher-sheets-1280-dark-zoom.png."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

APPS = ("drive", "photos", "sheets", "docs", "slides", "kanban", "notes")
EDITORS = ("sheets", "docs", "slides")  # their own pages; the rest live inside Drive's page


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c130e", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    def targets(): return S.snapshot().get("targets", {})
    def cells(): return sorted(k for k in targets() if k.startswith("bar:app:"))
    def go(app):
        if app in EDITORS or app == "drive":
            S.open(app); time.sleep(3); return
        S.open("drive"); time.sleep(3)
        S.click_text("bar:logo"); time.sleep(1)
        S.click_text("bar:app:" + app); time.sleep(3)
    def dark(on):
        S.pg.evaluate("on => localStorage.setItem('starbase_drive_dark', on ? '1' : '0')", on)
    for mode in ("light", "dark"):
        dark(mode == "dark")
        for app in APPS:
            go(app)
            tg = targets()
            rec(f"{app} {mode}: no quick logos or four-squares button", not any(k in tg for k in ("workspace:drive", "workspace:photos")), "")
            S.click_text("bar:logo")
            rec(f"{app} {mode}: ONE panel, 7 apps", S.wait_for(lambda: len(cells()) == 7, secs=8) and "bar:apps-panel" in targets(), str(cells()))
            S.shot(f"{br}-c130e-{app}-switcher-{mode}")
            S.key("Escape"); time.sleep(0.5)
            rec(f"{app} {mode}: Esc closes the panel", "bar:apps-panel" not in targets())
    dark(False)
    # picking another app switches to it (Drive -> Sheets file page, Sheets -> Drive)
    go("drive"); S.click_text("bar:logo"); S.click_text("bar:app:kanban"); time.sleep(3)
    rec("drive -> kanban: kanban page shows", "bar:logo" in targets())
    S.open("sheets"); time.sleep(3); S.click_text("bar:logo"); S.click_text("bar:app:drive"); time.sleep(3)
    rec("sheets -> drive: back on Drive", "/sheets" not in S.pg.url, S.pg.url)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
