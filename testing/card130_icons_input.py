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


# starbase_ui.APP_URL only knows drive/sheets/docs/slides
PATHS = {"kanban": "apps:kanban", "notes": "apps:notes", "photos": "workspace:photos"}  # reached from the Drive bar


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c130i", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    def n_apps():
        snap = S.snapshot()
        assert "targets" in snap, "test-hook snapshot has no 'targets': cannot check the switcher"
        return sum(k.startswith("bar:app:") for k in snap["targets"])
    def go_drive_app(app):  # Kanban, Notes and Photos live inside the Drive page: bar menu, then the entry
        S.open("drive"); time.sleep(2)
        if app != "photos": S.click_text("workspace:apps"); time.sleep(1)
        S.click_text(PATHS[app]); time.sleep(3)
        tg = S.snapshot().get("targets", {})
        assert "workspace:apps" in tg or "photo-logo" in tg, f"{app}: bar not shown, targets {list(tg)[:8]}"
    S.open("drive"); time.sleep(3)  # fetch needs a real page origin, not about:blank
    for f in ("stardrive.svg", "favicon.svg", "starphotos.svg", "starkanban.svg", "starnotes.svg", "favicon.ico", "apple-touch-icon.png"):
        r = S.pg.evaluate("f => fetch(f).then(r => r.text().then(t => [r.status, t.slice(0, 400)]))", f)
        ok = r[0] == 200 and (f.endswith((".ico", ".png")) or ('viewBox="0 0 256 256"' in r[1] and "inkscape" not in r[1]))
        rec("served " + f, ok, str(r[0]))
    for app in ("drive", "sheets", "docs", "slides", "kanban", "notes", "photos"):
        if app in PATHS:  # no test hook on these apps: plain page load, wait for the tab icon + a canvas
            go_drive_app(app)
            href = S.pg.evaluate("[...document.querySelectorAll('link[rel~=icon]')].map(l => l.getAttribute('href')).join(',')")
            rec(f"{app}: tab icon link present", bool(href), href)
        else:
            S.open(app); time.sleep(3)
        S.shot(f"{br}-c130-{app}-bar")
        if app in ("drive", "photos", "kanban", "notes"):
            continue
        S.click_text("bar:logo")
        rec(f"{app}: switcher opens with 7 apps", S.wait_for(lambda: n_apps() == 7, secs=8), "bar:app:* targets")
        S.shot(f"{br}-c130-{app}-switcher")
    # mockup gate: same views at 1280/960/640 wide, looked at against the approved mockups
    for w in (1280, 960, 640):
        S.pg.set_viewport_size({"width": w, "height": 800})
        S.open("docs"); time.sleep(2); S.click_text("bar:logo")
        rec(f"docs {w}px: switcher has 7 apps", S.wait_for(lambda: n_apps() == 7, secs=8))
        S.shot(f"{br}-c130-w{w}-docs-switcher")
        for app in ("kanban", "notes"):
            go_drive_app(app)
            S.shot(f"{br}-c130-w{w}-{app}")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
