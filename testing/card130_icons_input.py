#!/usr/bin/env python3
# Last updated: 2026-12-01T00:00:00Z
"""Real-input check of the card 130 app icons (new set: Notes sticky note, Slides screen+chart, Kanban columns, Docs page).
Run:  card130_icons_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Expects: tab icons served are the -small drawings (stardrive.svg, favicon.svg ... 256 viewBox, no inkscape); in every app
the top-bar logo opens the switcher with 7 apps; shots: <browser>-c130-<app>-bar (top bar), -switcher (panel, light + dark).
LOOK against ~/.cache/mockups/card130-icons/switcher-*.png and tabs-*.png: Notes yellow sticky note, Slides coral
screen on a stand with a chart, Kanban three columns of cards, Docs page with folded corner; crisp at 16 px."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c130i", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    for f in ("stardrive.svg", "favicon.svg", "starphotos.svg", "starkanban.svg", "starnotes.svg", "favicon.ico", "apple-touch-icon.png"):
        r = S.pg.evaluate("f => fetch(f).then(r => r.text().then(t => [r.status, t.slice(0, 400)]))", f)
        ok = r[0] == 200 and (f.endswith((".ico", ".png")) or ('viewBox="0 0 256 256"' in r[1] and "inkscape" not in r[1]))
        rec("served " + f, ok, str(r[0]))
    for app in ("drive", "sheets", "docs", "slides", "kanban", "notes", "photos"):
        S.open(app); time.sleep(3)
        S.shot(f"{br}-c130-{app}-bar")
        if app in ("drive", "photos", "kanban", "notes"):
            continue
        S.click_text("bar:logo")
        def n_apps():
            snap = S.snapshot()
            assert "targets" in snap, "test-hook snapshot has no 'targets': cannot check the switcher"
            return sum(k.startswith("bar:app:") for k in snap["targets"])
        rec(f"{app}: switcher opens with 7 apps", S.wait_for(lambda: n_apps() == 7, secs=8), "bar:app:* targets")
        S.shot(f"{br}-c130-{app}-switcher")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
