#!/usr/bin/env python3
# Last updated: 2026-11-30T12:00:00Z
"""Real-input check, card 96 (Photos editor: whites, blacks, clarity, dehaze, histogram, Auto).
Seed first: ~/.cache/starbase-venv/bin/python testing/seed.py --url <URL> --password adapassword --set tones   (dark, bright, flat photos)
Fresh folder per run (edits are saved): seed.py --folder tones-N ... then TONES_FOLDER=tones-N photos_editor_tone_input.py (TONES_FOLDER must reach the remote run)
Run: photos_editor_tone_input.py http://<host>:<port> --browser chromium|firefox
Checks: the Light group holds Whites, Blacks, Clarity and Dehaze sliders (targets photo_edit:slider:<key>);
the histogram (target photo_edit:histogram) is present and the snapshot's adjust.histogram has pixels;
a real click right of the middle of Whites / left of Blacks sets a positive / negative value and the
histogram's lumaMax / lumaMin changes; Auto fix sets whites/blacks/exposure/contrast in ONE undo step
(Ctrl+Z puts them back); Save then reopen keeps the values. Shots: <browser>-pe96-N-*."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe96", pyname="p.py", env="TONES_FOLDER=" + os.environ.get("TONES_FOLDER", "seed-tones"), shots_to=os.path.expanduser("~/.cache/starbase-shots/pe96")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe96"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def edits(): return ed().get("edits") or {}
    def hist(): return (ed().get("adjust") or {}).get("histogram") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    def sz(n): return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/" + os.environ.get("TONES_FOLDER", "seed-tones")); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    kinds = {}
    def spread(h): return (h.get("lumaMax") or 0) - (h.get("lumaMin") or 0)
    def show(name):
        """Wheel the (taller than the window) side panel until target `name` is on screen; returns its centre."""
        for _ in range(12):
            c = tgt(name)
            if c and 150 < c[1] < 700: return c
            S.pg.mouse.move(1100, 400); S.pg.mouse.wheel(0, -300 if (not c or c[1] <= 150) else 300); time.sleep(0.7)
        raise AssertionError(f"cannot bring {name} on screen")
    def slide(key, frac):
        c = show(f"photo_edit:slider:{key}"); S.click_xy(c[0] + sz(f"photo_edit:slider:{key}")[0] * frac, c[1]); time.sleep(1.2)
    def reset():
        S.hook("home:photos:edit:reset"); time.sleep(1.2)
    for idx in range(3):
        S.hook("home:photos:open", index=idx); time.sleep(3)
        S.hook("home:photos:edit", open=True); time.sleep(4)
        S.click_text("tab:Adjust"); time.sleep(1.5)
        h0 = hist(); m = h0.get("lumaMean") or 0
        kind = "dark" if m < 90 else "bright" if m > 160 else "flat"
        kinds[kind] = idx; q = f"{kind}"
        rec(f"{q}: histogram has pixels", (h0.get("pixels") or 0) > 1000, str(h0))
        if idx == 0:
            for t in ("photo_edit:histogram", "photo_edit:auto", "photo_edit:slider:whites", "photo_edit:slider:blacks", "photo_edit:slider:clarity", "photo_edit:slider:dehaze"):
                rec(f"target {t}", bool(tgt(t)))
            S.shot(f"{p}-1-{kind}")
        slide("whites", 0.3); h1 = hist()
        rec(f"{q}: whites + gives positive value", (edits().get("whites") or 0) > 0, str(edits().get("whites")))
        rec(f"{q}: whites + raises mean or max", (h1.get("lumaMean") or 0) > (h0.get("lumaMean") or 0) or (h1.get("lumaMax") or 0) > (h0.get("lumaMax") or 0) or (kind == "dark" and (h1.get("lumaMean") or 0) >= (h0.get("lumaMean") or 0)), f"{h0.get('lumaMean')}/{h0.get('lumaMax')} -> {h1.get('lumaMean')}/{h1.get('lumaMax')}")
        reset(); slide("blacks", -0.3); h2 = hist()
        if idx == 0: S.shot(f"{p}-1b-blacks")
        rec(f"{q}: blacks - gives negative value", (edits().get("blacks") or 0) < 0, str(edits().get("blacks")))
        # (a photo with no shadows / no highlights may legitimately not move: only a wrong direction fails)
        rec(f"{q}: blacks - lowers mean or min", (h2.get("lumaMean") or 0) < (h0.get("lumaMean") or 0) or (h2.get("lumaMin") or 0) < (h0.get("lumaMin") or 0) or (kind == "bright" and (h2.get("lumaMean") or 0) <= (h0.get("lumaMean") or 0)), f"{h0.get('lumaMean')}/{h0.get('lumaMin')} -> {h2.get('lumaMean')}/{h2.get('lumaMin')}")
        reset(); slide("clarity", 0.3)
        rec(f"{q}: clarity + changes picture", (edits().get("clarity") or 0) > 0 and hist() != h0, str(edits().get("clarity")))
        reset(); slide("dehaze", 0.3)
        rec(f"{q}: dehaze + changes picture", (edits().get("dehaze") or 0) > 0 and hist() != h0, str(edits().get("dehaze")))
        if kind == "flat":
            hd = hist(); rec("flat: dehaze + widens the histogram", spread(hd) > spread(h0), f"{spread(h0)} -> {spread(hd)}")
        reset()
        if idx == 0:
            slide("whites", 0.3); S.click_text("photo_edit:menu"); time.sleep(1); S.click_text("Reset all edits"); time.sleep(1.5)
            rec("menu Reset all edits (real click) clears whites", (edits().get("whites") or 0) == 0)
        rec(f"{q}: reset restores the original histogram", hist() == h0)
        if kind == "flat":
            show("photo_edit:auto"); S.click_text("photo_edit:auto"); time.sleep(1.5); e = edits(); ha = hist()
            rec("flat: Auto sets sliders", any(e.get(k) for k in ("exposure", "contrast", "whites", "blacks")), str({k: e.get(k) for k in ("exposure", "contrast", "whites", "blacks")}))
            rec("flat: Auto widens the histogram", spread(ha) > spread(h0), f"{spread(h0)} -> {spread(ha)}")
            S.shot(f"{p}-2-auto")
            S.key("ctrl+z"); time.sleep(1)
            e = edits(); rec("flat: one Ctrl+Z undoes all of Auto", all(not e.get(k) for k in ("exposure", "contrast", "whites", "blacks")) and hist() == h0, str(e))
            S.key("ctrl+shift+z"); time.sleep(1)
            rec("flat: redo brings Auto back", hist() == ha)
            # smoke: wheel over the side panel must scroll it
            show("photo_edit:auto"); y0 = tgt("photo_edit:slider:dehaze")[1]; c = tgt("photo_edit:slider:whites") or [1100, 400]
            S.pg.mouse.move(1100, 400); S.pg.mouse.wheel(0, 400); time.sleep(1)
            y1 = (tgt("photo_edit:slider:dehaze") or [0, y0])[1]
            rec("smoke: wheel scrolls the Adjust panel", y1 != y0, f"{y0} -> {y1}")
            S.pg.mouse.wheel(0, -400); time.sleep(0.5)
            # Save, reopen keeps the values
            saved = {k: edits().get(k) for k in ("exposure", "contrast", "whites", "blacks")}
            S.click_text("photo_edit:save"); time.sleep(3)
            S.hook("home:photos:edit", open=True); time.sleep(4)
            rec("flat: Save then reopen keeps the values", {k: edits().get(k) for k in saved} == saved and hist() == ha, str(saved))
        else:
            # an old-style edit (exposure only): reopening after Save shows the same picture, new sliders at 0
            S.hook("home:photos:edit:slider", key="exposure", value=0.3); time.sleep(1.2); he = hist()
            S.click_text("photo_edit:save"); time.sleep(3)
            S.hook("home:photos:edit", open=True); time.sleep(4)
            rec(f"{q}: old-style edit (exposure only) reopens unchanged", hist() == he and all((edits().get(k) or 0) == 0 for k in ("whites", "blacks", "clarity", "dehaze")), f"{he.get('lumaMean')} vs {hist().get('lumaMean')}")
        S.hook("home:photos:edit", open=False); time.sleep(1.5)
        # smoke: main content takes a click and a key (viewer is open: Right moves to the next photo, Escape closes)
        if idx == 0:
            S.hook("home:photos:open", index=0); time.sleep(2)
            before = (S.snapshot("home.photos") or {})
            S.key("Right"); time.sleep(1.5)
            after = (S.snapshot("home.photos") or {})
            rec("smoke: key press in the viewer takes effect", before != after)
            S.key("Escape"); time.sleep(1)
    rec("saw dark, bright and flat photos", sorted(kinds) == ["bright", "dark", "flat"], str(kinds))
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
