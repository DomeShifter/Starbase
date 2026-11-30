#!/usr/bin/env python3
# Last updated: 2026-11-29T23:47:54Z
"""Real-input check of the shared side panel (card #54 step 1) on the Photos viewer's Info panel.
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps   (into ada/seed-gps).
Run:  photos_side_panel_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Expects (Photo Mode is always dark):
 1. window 1600 x 900: Info (viewer:info) opens the panel at 360 px (snapshot home.photos.viewer.info_width)
    and it pushes the picture aside (info_pushed true);
 2. dragging its left edge (target viewer:info:resize) 100 px to the left widens it to ~460 px;
    dragging far right stops at 280 px; far left stops at half the window (800);
 3. the close X (viewer:info:close) shuts it; I opens it again at the SAME width;
 4. reload with the panel open, open the first photo again: Info is already open, same width
    (web: localStorage starbase.side.photos-info);
 5. window 1000 x 800: the panel lies over the picture (info_pushed false) with a soft shadow.
Screenshots: <browser>-side-1-wide, -2-resized, -3-narrow-overlay (look: header, X, edge, shadow)."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/psp", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(user)
    S.pg.set_viewport_size({"width": 1600, "height": 900})
    tg = lambda: S.snapshot("targets") or {}
    vw = lambda: S.snapshot("home.photos.viewer") or {}

    def open_viewer():
        S.open("drive"); S.hook("home:folder", path=f"{user}/seed-gps"); time.sleep(2); S.hook("home:photos", on=True); time.sleep(2)
        S.hook("home:photos:enable"); time.sleep(8); S.hook("home:photos:tab", tab="photos")
        S.hook("home:photos:open", index=0); time.sleep(3)

    def drag_edge(dx):
        x, y = tg()["viewer:info:resize"]
        S._at(x, y); subprocess.run(["xdotool", "mousedown", "1"], check=True)
        for k in range(1, 11):
            S._at(x + dx * k / 10, y)
        subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(1)
        return vw().get("info_width")

    open_viewer()
    if vw().get("info"):  # a previous run left it open: start closed
        S.click_text("viewer:info:close"); time.sleep(1)
    S.click_text("viewer:info"); time.sleep(1.5)
    v = vw()
    rec("Info opens at 360 and pushes aside on a wide window", v.get("info") is True and v.get("info_width") == 360 and v.get("info_pushed") is True, str({k: v.get(k) for k in ("info", "info_width", "info_pushed")}))
    rec("header close + resize edge have targets", "viewer:info:close" in tg() and "viewer:info:resize" in tg())
    S.shot(f"{br}-side-1-wide")
    w = drag_edge(-100)
    rec("drag left widens (~460)", w is not None and 440 <= w <= 480, f"width={w}")
    S.shot(f"{br}-side-2-resized")
    rec("drag far right stops at 280", drag_edge(400) == 280, f"width={vw().get('info_width')}")
    rec("drag far left stops at half the window (800)", drag_edge(-900) == 800, f"width={vw().get('info_width')}")
    w = drag_edge(380)  # back to ~420
    S.click_text("viewer:info:close"); time.sleep(1)
    rec("close X shuts it", vw().get("info") is False)
    S.key("i"); time.sleep(1)
    rec("I reopens at the same width", vw().get("info") is True and vw().get("info_width") == w, f"before={w} after={vw().get('info_width')}")
    S.pg.reload(wait_until="commit"); time.sleep(3)
    open_viewer()
    v = vw()
    rec("after reload: open and same width", v.get("info") is True and v.get("info_width") == w, f"want {w}, got {v.get('info')} {v.get('info_width')}")
    S.pg.set_viewport_size({"width": 1000, "height": 800}); time.sleep(2)
    v = vw()
    rec("narrow window: overlays (not pushed)", v.get("info") is True and v.get("info_pushed") is False, str({k: v.get(k) for k in ("info", "info_width", "info_pushed")}))
    S.shot(f"{br}-side-3-narrow-overlay")
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
