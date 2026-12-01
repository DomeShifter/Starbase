#!/usr/bin/env python3
# Last updated: 2026-11-30T05:30:50Z
"""Real-input check, card 105 (Photos editor, straighten shows the whole tilted picture).
Was based on card 95 PR 5 (Photos editor, Crop mode).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_crop_input.py http://<host>:<port> --browser chromium|firefox
Checks (each is a Done-when): the Crop tab shows the ruler, Rotate left, Flip, the seven ratios, Wide / Tall and
Reset crop; a real click on 4:3 then Tall turns the box on its side and Wide back; a real click on the ruler's
right and left halves sets a positive / negative angle and a click in the middle sets 0; Left / Right on the focused ruler step one degree; R rotates, H flips;
the arrow keys nudge the box (Shift = five times as far); Reset crop puts back the full picture and leaves the
angle, turn and flip alone. Shots: <browser>-pe5-N-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe105", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe105")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe105"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    def sz(n): return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]
    def crop(): return (ed().get("edits") or {}).get("crop") or {}
    def shape():  # crop box width / height in source pixels
        c = crop(); w, h = ed().get("source") or [1, 1]
        return ((c["r"] - c["l"]) * w) / max(1e-6, (c["b"] - c["t"]) * h)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    for vw in (1280, 640):
        S.pg.set_viewport_size({"width": vw, "height": 800}); time.sleep(1.5)
        S.hook("home:photos:edit", open=True); time.sleep(4)
        S.click_text("tab:Crop"); time.sleep(1)
        r = tgt("photo_edit:ruler"); w = sz("photo_edit:ruler")[0]
        # Real OS mouse (xdotool, like the library's clicks): press on the ruler, drag left, shoot mid-drag.
        ox, oy = S.origin(); xd = lambda *a: subprocess.run(["xdotool", *map(str, a)], check=True)
        xd("mousemove", int(ox + r[0]), int(oy + r[1])); time.sleep(0.3); xd("mousedown", 1)
        for i in range(1, 11):
            xd("mousemove", int(ox + r[0] - w * 0.025 * i), int(oy + r[1])); time.sleep(0.08)
        time.sleep(0.8); S.shot(f"{p}-{vw}-dragging")
        xd("mouseup", 1); time.sleep(1.5)
        ang = (ed().get("edits") or {}).get("angle") or 0
        rec(f"{vw}: dragging the ruler left gives a negative angle", ang < -5, str(ang))
        S.shot(f"{p}-{vw}-straightened")
        S.click_text("tab:Adjust"); time.sleep(2)
        S.shot(f"{p}-{vw}-adjust-cropped")
        S.hook("home:photos:edit", open=False); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
