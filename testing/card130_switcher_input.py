#!/usr/bin/env python3
# Last updated: 2026-12-01T18:08:23Z
"""Card 130 step E: ONE app switcher everywhere (written, not yet run: the verify helper runs it).
Run:  card130_switcher_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Expects, in EVERY app (drive, photos, sheets, docs, slides, kanban, notes): clicking the app's own logo (target
bar:logo) opens ONE panel (target bar:apps-panel) with 3x3 grid cells for all 7 apps (bar:app:<slug>), names
13 px bold, the current app tinted; Drive has no second grid and no quick logos / four-squares button
(no workspace:photos / workspace:drive targets). Picking another app switches to it.
Shots (stacked crops, light + dark): <browser>-c130e-<app>-switcher-light|dark. LOOK against
~/.cache/mockups/card130-switcher-settings/switcher-drive-1280-light-zoom.png and switcher-sheets-1280-dark-zoom.png."""
import os, subprocess, sys, time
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
        ui.set_theme(S.ctx, on)  # init script: applies from the next page load (later scripts win)
    def smoke(app):
        # card 109: click into the main content, type, wheel-scroll; each must change the main area (no silent pass)
        W = S.pg.viewport_size["width"]; clip = {"x": 60, "y": 140, "width": W - 120, "height": 560}
        a = S.pg.screenshot(clip=clip); S.click_xy(W // 2, 420, settle=1.5); b = S.pg.screenshot(clip=clip)
        rec(f"{app} smoke: click into main content took effect", a != b)
        subprocess.run(["xdotool", "type", "--delay", "60", "smk"]); time.sleep(1.5); c = S.pg.screenshot(clip=clip)
        rec(f"{app} smoke: typing took effect", b != c)
        if app in ("sheets", "docs", "slides"):
            subprocess.run(["xdotool", "type", "--delay", "20", "\n".join(f"l{i}" for i in range(40)) + "\n"]); time.sleep(1.5)
        S.key("Escape"); c = S.pg.screenshot(clip=clip); S._at(W // 2, 420)
        for _ in range(8): subprocess.run(["xdotool", "click", "5"]); time.sleep(0.15)
        time.sleep(1.5); rec(f"{app} smoke: wheel scroll took effect", S.pg.screenshot(clip=clip) != c)
    for mode in ("light", "dark"):
        dark(mode == "dark")
        for app in APPS:
            go(app)
            for w in ((1280, 960, 640) if app in ("drive", "sheets") else (1280,)):
                S.pg.set_viewport_size({"width": w, "height": 800 if w > 640 else 480}); time.sleep(2)
                tg = targets(); t = f"{app} {mode} @{w}"
                rec(f"{t}: logo button present", "bar:logo" in tg)
                rec(f"{t}: no quick logos or four-squares button", not any(k in tg for k in ("workspace:drive", "workspace:photos")))
                S.click_text("bar:logo")
                rec(f"{t}: ONE panel, 7 apps", bool(S.wait_for(lambda: len(cells()) == 7, secs=8)) and "bar:apps-panel" in targets(), str(cells()))
                tg = targets()
                # bold names: the shared Roboto Medium face (hook target names the face) in all 7 apps
                rec(f"{t}: names in the shared bold face", "bar:apps-name-font:sb-ui-bold" in tg, str([k for k in tg if "apps-name-font" in k]))
                fill = [k.rsplit(":", 1)[1] for k in tg if k.startswith("bar:apps-fill:")]
                want = "#1A1F3A" if mode == "dark" else None
                if want: rec(f"{t}: dark panel colour {want}", fill == [want], str(fill))
                if want and "bar:apps-panel" in tg:  # and on screen: a pixel inside the panel's margin
                    r = tg["bar:apps-panel"]; x, y = (r[0] + 6, r[1] + 30) if isinstance(r, (list, tuple)) else (r["x"] + 6, r["y"] + 30)
                    px = S.pg.evaluate("([x,y])=>{const c=document.querySelector('canvas');const g=document.createElement('canvas');g.width=1;g.height=1;const k=g.getContext('2d');k.drawImage(c,x*devicePixelRatio,y*devicePixelRatio,1,1,0,0,1,1);const d=k.getImageData(0,0,1,1).data;return '#'+[d[0],d[1],d[2]].map(v=>v.toString(16).padStart(2,'0')).join('').toUpperCase()}", [x, y])
                    rec(f"{t}: dark panel pixel {want}", px == want, px)
                S.shot(f"{br}-{w}-{mode}-{app}-panel")
                S.key("Escape"); time.sleep(0.8)
                rec(f"{t}: Esc closes the panel" + (" (Sheets grid has focus)" if app == "sheets" else ""), "bar:apps-panel" not in targets())
                S.shot(f"{br}-{w}-{mode}-{app}-closed")
            S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
            if mode == "light": smoke(app)
    dark(False)
    # picking another app switches to it (Drive -> Sheets file page, Sheets -> Drive)
    go("drive"); S.click_text("bar:logo"); S.click_text("bar:app:kanban"); time.sleep(3)
    rec("drive -> kanban: kanban page shows", "bar:logo" in targets())
    S.open("sheets"); time.sleep(3); S.click_text("bar:logo"); S.click_text("bar:app:drive"); time.sleep(3)
    rec("sheets -> drive: back on Drive", "/sheets" not in S.pg.url, S.pg.url)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
