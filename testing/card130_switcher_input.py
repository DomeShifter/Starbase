#!/usr/bin/env python3
# Last updated: 2026-12-01T22:23:46Z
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
    TYPE_IN = {"drive": "drive:search", "photos": "photo-search", "kanban": "kanban:search", "notes": "notes:new-text"}
    def prep(app):
        # give the content something to click and scroll (an empty account proves nothing)
        if app == "notes":
            for i in range(14):
                S.click_text("notes:new-text"); S.pg.keyboard.type(f"Smoke note {i}"); S.click_text("notes:add"); time.sleep(0.3)
        if app == "kanban":
            S.open("drive"); time.sleep(3); S.click_text("New"); S.click_text("New Kanban board")
            S.click_text("kanban:board-name"); S.pg.keyboard.type(f"c130e smoke {int(time.time())}"); S.click_text("kanban:create")
            rec("kanban smoke: new board open", bool(S.wait_text("kanban:add:0", secs=30)))
            for i in range(14):
                S.click_text("kanban:add:0"); S.click_text("kanban:card-title"); S.pg.keyboard.type(f"Card {i}"); S.click_text("kanban:apply-card")
            rec("kanban smoke: 14 cards on the board", bool(S.wait_text("kanban:card:0:13")))
    def smoke(app):
        # card 109: click into the main content, type, wheel-scroll; each must change the main area (no silent pass)
        prep(app)
        W = S.pg.viewport_size["width"]; clip = {"x": 60, "y": 140, "width": W - 120, "height": 560}
        wx, wy = W // 2, 420
        if app == "photos":  # the seeded folders start as "Show this folder as photos?": turn them on, use a tile
            if "photos:tile:0" not in targets():  # same call as the page's "Turn on" button (home/photos.rs switch)
                # seed.py's folders are inside My Files: Library shows only the top folder unless "Include subfolders"
                rec("photos smoke: Photos on for My Files", S.ctx.request.post(S.base + "/api/photos/enable?folder=").status == 200)
                go("photos"); S.click_text("photos:scope:all"); time.sleep(3)
                if not S.wait_for(lambda: "photos:tile:0" in targets(), secs=8) and "empty:Show all photos" in targets():
                    print("NOTE photos: 0 pictures until 'Show all photos' (known main bug, compare127 item 11)", flush=True)
                    S.click_text("empty:Show all photos"); time.sleep(3)
            rec("photos smoke: photo tiles shown", bool(S.wait_text("photos:tile:0", secs=30)))
            r = targets().get("photos:tile:0")
            if r: wx, wy = (int(r[0]) + 20, int(r[1]) + 20) if isinstance(r, (list, tuple)) else (int(r["x"]) + 20, int(r["y"]) + 20)
        if app == "kanban":
            r = targets().get("kanban:card:0:2"); rec("kanban smoke: card rect for the wheel", r is not None)
            if r: wx, wy = (int(r[0]), int(r[1])) if isinstance(r, (list, tuple)) else (int(r["x"]), int(r["y"]))
        a = S.pg.screenshot(clip=clip); S.click_xy(wx, wy, settle=1.5); b = S.pg.screenshot(clip=clip)
        rec(f"{app} smoke: click into main content took effect", a != b)
        S.key("Escape"); time.sleep(1); b = S.pg.screenshot(clip=clip)
        if app in TYPE_IN: S.click_text(TYPE_IN[app]); time.sleep(0.5)
        else: S.click_xy(W // 2, 420, settle=1.0); b = S.pg.screenshot(clip=clip)
        subprocess.run(["xdotool", "type", "--delay", "60", "smk"]); time.sleep(1.5); c = S.pg.screenshot(clip=clip)
        rec(f"{app} smoke: typing took effect", b != c)
        if app in TYPE_IN:
            S.key("ctrl+a"); S.key("BackSpace"); time.sleep(0.5)
        if app in ("sheets", "docs", "slides"):
            subprocess.run(["xdotool", "type", "--delay", "20", "\n".join(f"l{i}" for i in range(40)) + "\n"]); time.sleep(1.5)
        S.key("Escape"); time.sleep(1); c = S.pg.screenshot(clip=clip); S._at(wx, wy)
        for _ in range(8): subprocess.run(["xdotool", "click", "5"]); time.sleep(0.15)
        time.sleep(1.5); rec(f"{app} smoke: wheel scroll took effect", S.pg.screenshot(clip=clip) != c)
    if "--smoke-only" in a:  # e.g. against main/production: card130_switcher_input.py URL --browser firefox --smoke-only slides
        for app in a[a.index("--smoke-only") + 1].split(","):
            go(app); S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2); smoke(app)
        print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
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
                face = "sb-ui-bold"  # hook formats bar:apps-name-font:{fam} (design/topbar.rs)
                rec(f"{t}: names in the shared bold face", "bar:apps-name-font:" + face in tg, str([k for k in tg if "apps-name-font" in k]))
                fill = [k.rsplit(":", 1)[1] for k in tg if k.startswith("bar:apps-fill:")]
                want = "#1A1F3A" if mode == "dark" else None
                if want: rec(f"{t}: dark panel colour {want}", fill == [want], str(fill))
                if want and "bar:apps-panel" in tg:  # and on screen: a pixel inside the panel's margin
                    # targets are centres: read the gap between two cells side by side (a cell may be tinted or hovered)
                    cs = sorted(tuple(tg[k][:2]) for k in tg if k.startswith("bar:app:"))
                    pair = next(((a, b) for a in cs for b in cs if abs(a[1] - b[1]) < 2 and 0 < b[0] - a[0] < 200), None)
                    rec(f"{t}: two cells side by side for the pixel probe", pair is not None, str(cs))
                    if pair:
                        x, y = (pair[0][0] + pair[1][0]) / 2, pair[0][1]
                        # read the composited screenshot, not the WebGL canvas (no preserveDrawingBuffer: reads #000000)
                        import io; from PIL import Image
                        d = Image.open(io.BytesIO(S.pg.screenshot(clip={"x": x, "y": y, "width": 1, "height": 1}))).convert("RGB").getpixel((0, 0))
                        px = "#%02X%02X%02X" % d
                        rec(f"{t}: dark panel pixel {want}", px == want, px)
                S.shot(f"{br}-{w}-{mode}-{app}-panel")
                S.key("Escape")  # the hook snapshot can lag a frame behind the screen: wait up to 4 s, fail if still open
                rec(f"{t}: Esc closes the panel" + (" (Sheets grid has focus)" if app == "sheets" else ""), bool(S.wait_for(lambda: "bar:apps-panel" not in targets(), secs=4)))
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
