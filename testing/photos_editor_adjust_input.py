#!/usr/bin/env python3
# Last updated: 2026-11-30T04:31:29Z
"""Real-input check, card 95 PR 4 (Photos editor, Adjust groups).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_adjust_input.py http://<host>:<port> --browser chromium|firefox
Checks: Light and Colour group heads; a real click folds a group; a real click on a slider's left half
sets a negative value; the group Reset shows only then and zeroes only its group; Tab to a slider and
the arrow keys nudge it (Shift = 10 steps); a double click resets it (card 97 P0); Auto fix and Red eye both exist; "Reset all edits" is in the
panel's menu (not loose) and works from there. Shots: <browser>-pe4-N-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe4", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe4")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe4"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    def grp(k): return next((g for g in (ed().get("adjust") or {}).get("groups", []) if g["key"] == k), {})
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    S.click_text("tab:Adjust"); time.sleep(1)
    for t in ("photo_edit:group:light", "photo_edit:group:colour", "photo_edit:auto", "photo_edit:red_eye", "photo_edit:menu", "photo_edit:slider:contrast", "photo_edit:slider:tint"):
        rec(f"target {t}", bool(tgt(t)))
    rec("no loose Reset all edits", not tgt("photo_edit:reset"))
    rec("no group Reset while unchanged", not tgt("photo_edit:group_reset:light"))
    S.shot(f"{p}-1-adjust")
    # Real click in the left quarter of the Contrast slider, and in the right quarter of Tint.
    def sz(n): return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]
    c = tgt("photo_edit:slider:contrast")  # targets are centres
    S.click_xy(c[0] - sz("photo_edit:slider:contrast")[0] * 0.3, c[1]); time.sleep(1)
    def scroll_to(name):  # real wheel over the panel until the target is inside the viewport
        import subprocess
        for _ in range(12):
            y = tgt(name)[1]
            if y < S.pg.evaluate("innerHeight") - 40: return
            S._at(c[0], c[1] if c[1] < 600 else 400); subprocess.run(["xdotool", "click", "--repeat", "3", "5"], check=True); time.sleep(0.6)
    def scroll_top():
        import subprocess
        S._at(c[0], 400); subprocess.run(["xdotool", "click", "--repeat", "15", "4"], check=True); time.sleep(0.8)
    scroll_to("photo_edit:slider:tint")
    t = tgt("photo_edit:slider:tint")  # re-read: the Light group's Reset button just appeared and may move things
    S.click_xy(t[0] + sz("photo_edit:slider:tint")[0] * 0.3, t[1]); time.sleep(1)
    e = ed().get("edits") or {}
    rec("click left of middle gives a negative contrast", (e.get("contrast") or 0) < 0, str(e.get("contrast")))
    rec("click right of middle gives a positive tint", (e.get("tint") or 0) > 0, str(e.get("tint")))
    rec("both groups show Reset", bool(tgt("photo_edit:group_reset:light")) and bool(tgt("photo_edit:group_reset:colour")))
    S.shot(f"{p}-2-fill-from-middle")
    scroll_top()
    S.click_text("photo_edit:group_reset:light"); time.sleep(1)
    e = ed().get("edits") or {}
    rec("Light reset to 0", e.get("contrast") == 0, str(e.get("contrast")))
    rec("Colour kept", (e.get("tint") or 0) > 0, str(e.get("tint")))
    rec("Light's Reset gone, Colour's stays", not tgt("photo_edit:group_reset:light") and bool(tgt("photo_edit:group_reset:colour")))
    # Fold.
    S.click_text("photo_edit:group:light"); time.sleep(1)
    rec("Light folds (its sliders leave)", bool(grp("light").get("folded")) and not tgt("photo_edit:slider:contrast"))
    S.shot(f"{p}-3-folded")
    S.click_text("photo_edit:group:light"); time.sleep(1)
    rec("Light unfolds", not grp("light").get("folded") and bool(tgt("photo_edit:slider:contrast")))
    scroll_top()
    # Arrow keys on a focused slider: click its handle area (middle), then press arrows.
    c = tgt("photo_edit:slider:contrast")
    S.click_xy(c[0], c[1]); time.sleep(0.8)
    v0 = (ed().get("edits") or {}).get("contrast") or 0
    S.key("Right"); S.key("Right"); S.key("Right")
    v1 = (ed().get("edits") or {}).get("contrast") or 0
    rec("arrow right x3 raises the focused slider by 3", v1 - v0 == 3, f"{v0} -> {v1}")
    S.key("shift+Left")
    v2 = (ed().get("edits") or {}).get("contrast") or 0
    rec("Shift+arrow left moves ten steps", v1 - v2 == 10, f"{v1} -> {v2}")
    # Double-click puts a slider back to 0 (the shared slider part, card 97 P0).
    S.double_click_text("photo_edit:slider:contrast"); time.sleep(0.8)
    v3 = (ed().get("edits") or {}).get("contrast")
    rec("double-click resets the slider to 0", v3 == 0, f"{v2} -> {v3}")
    # Real drag (card 97 P0): press on the Contrast handle (middle, 0), move right by a quarter of the width, release.
    import subprocess
    c = tgt("photo_edit:slider:contrast"); w = sz("photo_edit:slider:contrast")[0]
    rec("contrast slider has a width", bool(c) and w > 0, str(w))
    S._at(c[0], c[1]); subprocess.run(["xdotool", "mousedown", "1"], check=True); time.sleep(0.2)
    for i in range(1, 6): S._at(c[0] + w * 0.05 * i, c[1])
    subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(0.8)
    vd = (ed().get("edits") or {}).get("contrast")
    rec("drag right by a quarter raises contrast about half way", vd is not None and 30 <= vd <= 70, str(vd))
    S.click_text("photo_edit:undo"); time.sleep(0.8)
    vu = (ed().get("edits") or {}).get("contrast")
    rec("Undo takes the whole drag back (one step)", vu == 0, f"{vd} -> {vu}")
    S.click_text("photo_edit:redo"); time.sleep(0.8)
    vr = (ed().get("edits") or {}).get("contrast")
    rec("Redo brings the drag back", vr == vd, f"{vu} -> {vr}")
    # Reset all lives in the menu.
    S.click_text("photo_edit:menu"); time.sleep(1)
    rec("menu has Reset all edits", bool(tgt("Reset all edits")))
    S.shot(f"{p}-4-menu")
    S.click_text("Reset all edits"); time.sleep(1)
    e = ed().get("edits") or {}
    rec("Reset all edits clears every slider", all((e.get(k) or 0) == 0 for k in ("contrast", "tint", "saturation", "shadows")))
    # Smoke (card 109): the wheel scrolls the panel under the pointer (a short window so it overflows).
    S.pg.set_viewport_size({"width": 1280, "height": 560}); time.sleep(2)
    y0 = (tgt("photo_edit:slider:contrast") or [0, None])[1]; pc = tgt("photo_edit:panel")
    if y0 is None or not pc:
        rec("wheel scrolls the panel", False, "contrast slider or panel target missing")
    else:
        S._at(pc[0], pc[1])
        for _ in range(3): subprocess.run(["xdotool", "click", "5"], check=True); time.sleep(0.3)
        time.sleep(1); y1 = (tgt("photo_edit:slider:contrast") or [0, -1e9])[1]
        rec("wheel scrolls the panel", y1 < y0 - 20, f"contrast y {y0:.0f} -> {y1:.0f}")
    S.hook("home:photos:edit", open=False); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
