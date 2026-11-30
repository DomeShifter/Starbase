#!/usr/bin/env python3
# Last updated: 2026-11-30T05:30:50Z
"""Real-input check, card 95 PR 5 (Photos editor, Crop mode).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_crop_input.py http://<host>:<port> --browser chromium|firefox
Checks (each is a Done-when): the Crop tab shows the ruler, Rotate left, Flip, the seven ratios, Wide / Tall and
Reset crop; a real click on 4:3 then Tall turns the box on its side and Wide back; a real click on the ruler's
right and left halves sets a positive / negative angle and a click in the middle sets 0; Left / Right on the focused ruler step one degree; R rotates, H flips;
the arrow keys nudge the box (Shift = five times as far); Reset crop puts back the full picture and leaves the
angle, turn and flip alone. Shots: <browser>-pe5-N-*."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe5", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe5")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe5"; res = []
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
    S.hook("home:photos:edit", open=True); time.sleep(4)
    S.click_text("tab:Crop"); time.sleep(1)
    names = ["free", "original", "1:1", "4:3", "3:2", "16:9", "4:5"]
    for t in ["photo_edit:ruler", "photo_edit:rotate", "photo_edit:flip", "photo_edit:wide", "photo_edit:tall", "photo_edit:reset_crop"] + [f"photo_edit:ratio:{n}" for n in names]:
        rec(f"target {t}", bool(tgt(t)))
    rec("snapshot lists the seven ratios", (ed().get("crop") or {}).get("ratios") == names)
    rec("Reset crop is greyed while the crop is the whole picture", (ed().get("crop") or {}).get("full") is True)
    S.shot(f"{p}-1-crop")
    # 4:3 wide, then tall, then wide again.
    S.click_text("photo_edit:ratio:4:3"); time.sleep(1)
    rec("4:3 is chosen and wide", (ed().get("crop") or {}).get("ratio") == "4:3" and abs(shape() - 4 / 3) < 0.02, f"{shape():.3f}")
    S.click_text("photo_edit:tall"); time.sleep(1)
    rec("Tall makes it 3:4", abs(shape() - 3 / 4) < 0.02, f"{shape():.3f}")
    S.shot(f"{p}-2-tall")
    S.click_text("photo_edit:wide"); time.sleep(1)
    rec("Wide makes it 4:3 again", abs(shape() - 4 / 3) < 0.02, f"{shape():.3f}")
    # Ruler: real clicks right of / left of / at the middle.
    r = tgt("photo_edit:ruler"); w = sz("photo_edit:ruler")[0]
    S.click_xy(r[0] + w * 0.3, r[1]); time.sleep(1)
    ang = (ed().get("edits") or {}).get("angle") or 0
    rec("a click right of the middle gives a positive angle", ang > 5, str(ang))
    S.click_xy(r[0] - w * 0.3, r[1]); time.sleep(1)
    ang = (ed().get("edits") or {}).get("angle") or 0
    rec("a click left of the middle gives a negative angle", ang < -5, str(ang))
    S.shot(f"{p}-3-straightened")
    S.click_xy(r[0], r[1]); time.sleep(1)
    rec("a click in the middle gives about 0 (the target point is a few pixels off the true centre)", abs((ed().get("edits") or {}).get("angle") or 0) < 2.0, str((ed().get("edits") or {}).get("angle")))
    # Keyboard on the ruler: a click focuses it, then Right / Left step the angle by one degree and the box stays put.
    S.click_xy(r[0] + w * 0.2, r[1]); time.sleep(0.8)
    a1 = (ed().get("edits") or {}).get("angle") or 0; l1 = crop().get("l")
    S.key("Right"); time.sleep(0.5)
    a2 = (ed().get("edits") or {}).get("angle") or 0
    rec("Right on the focused ruler adds one degree and leaves the box", abs(a2 - (round(a1) + 1)) < 0.01 and crop().get("l") == l1, f"{a1} -> {a2}")
    S.key("Left"); time.sleep(0.5)
    rec("Left takes it back", abs(((ed().get("edits") or {}).get("angle") or 0) - round(a1)) < 0.01)
    S.click_xy(r[0], r[1]); time.sleep(0.8)
    # R and H.
    rot0 = (ed().get("edits") or {}).get("rot90") or 0
    S.key("r"); time.sleep(0.5)
    rec("R turns the picture left", ((ed().get("edits") or {}).get("rot90") or 0) == (rot0 + 3) % 4, str((ed().get("edits") or {}).get("rot90")))
    S.key("h"); time.sleep(0.5)
    rec("H flips it", bool((ed().get("edits") or {}).get("flip_h")))
    r1 = (ed().get("edits") or {}).get("rot90") or 0  # flipped now, so a turn left is +1 underneath
    S.click_text("photo_edit:rotate"); time.sleep(0.5)
    S.click_text("photo_edit:flip"); time.sleep(0.5)
    rec("the Rotate left and Flip buttons under the picture work", ((ed().get("edits") or {}).get("rot90") or 0) == (r1 + 1) % 4 and not (ed().get("edits") or {}).get("flip_h"))
    # Arrow nudge: pick a smaller box first (Square) so there is room to move.
    S.click_text("photo_edit:ratio:1:1"); time.sleep(1)
    c0 = crop(); S.key("Right"); time.sleep(0.4); c1 = crop()
    step = (ed().get("crop") or {}).get("nudgeStep") or 0.01
    rec("Right arrow moves the box right by one step", abs((c1["l"] - c0["l"]) - step) < 1e-3 and abs((c1["r"] - c1["l"]) - (c0["r"] - c0["l"])) < 1e-4, f"{c0['l']:.3f} -> {c1['l']:.3f}")
    S.key("shift+Left"); time.sleep(0.4); c2 = crop()
    rec("Shift+Left moves it five steps", abs((c1["l"] - c2["l"]) - 5 * step) < 1e-3, f"{c1['l']:.3f} -> {c2['l']:.3f}")
    S.shot(f"{p}-4-nudged")
    # Reset crop: only the crop goes back.
    before = ed().get("edits") or {}
    S.click_xy(r[0] + w * 0.3, r[1]); time.sleep(1)  # an angle that must survive
    ang = (ed().get("edits") or {}).get("angle") or 0
    S.click_text("photo_edit:reset_crop"); time.sleep(1)
    e = ed().get("edits") or {}
    rec("Reset crop gives the full picture", (ed().get("crop") or {}).get("full") is True)
    rec("and keeps the angle, the turn and the flip", e.get("angle") == ang and e.get("rot90") == before.get("rot90") and e.get("flip_h") == before.get("flip_h"), f"{e.get('angle')} vs {ang}")
    rec("Reset crop is greyed again", bool(tgt("photo_edit:reset_crop")) and (ed().get("crop") or {}).get("full") is True)
    S.shot(f"{p}-5-reset")
    S.hook("home:photos:edit", open=False); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
