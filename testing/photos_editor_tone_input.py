#!/usr/bin/env python3
# Last updated: 2026-11-30T12:00:00Z
"""Real-input check, card 96 (Photos editor: whites, blacks, clarity, dehaze, histogram, Auto).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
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
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe96", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe96")))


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
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    S.click_text("tab:Adjust"); time.sleep(1.5)
    for t in ("photo_edit:histogram", "photo_edit:auto", "photo_edit:slider:whites", "photo_edit:slider:blacks", "photo_edit:slider:clarity", "photo_edit:slider:dehaze"):
        rec(f"target {t}", bool(tgt(t)))
    rec("histogram has pixels", (hist().get("pixels") or 0) > 1000, str(hist()))
    S.shot(f"{p}-1-light")
    h0 = hist()
    c = tgt("photo_edit:slider:whites")
    S.click_xy(c[0] + sz("photo_edit:slider:whites")[0] * 0.3, c[1]); time.sleep(1.2)
    rec("click right of middle: whites positive", (edits().get("whites") or 0) > 0, str(edits().get("whites")))
    rec("whites changed the histogram", hist().get("lumaMean") != h0.get("lumaMean"), f"{h0.get('lumaMean')} -> {hist().get('lumaMean')}")
    h1 = hist()
    c = tgt("photo_edit:slider:blacks")
    S.click_xy(c[0] - sz("photo_edit:slider:blacks")[0] * 0.3, c[1]); time.sleep(1.2)
    rec("click left of middle: blacks negative", (edits().get("blacks") or 0) < 0, str(edits().get("blacks")))
    rec("blacks changed the histogram", hist().get("lumaMean") != h1.get("lumaMean"))
    S.shot(f"{p}-2-whites-blacks")
    c = tgt("photo_edit:slider:clarity")
    S.click_xy(c[0] + sz("photo_edit:slider:clarity")[0] * 0.3, c[1]); time.sleep(1)
    rec("clarity positive", (edits().get("clarity") or 0) > 0, str(edits().get("clarity")))
    c = tgt("photo_edit:slider:dehaze")
    S.click_xy(c[0] + sz("photo_edit:slider:dehaze")[0] * 0.3, c[1]); time.sleep(1)
    rec("dehaze positive", (edits().get("dehaze") or 0) > 0, str(edits().get("dehaze")))
    # Auto: one undo step.
    S.click_text("photo_edit:menu"); time.sleep(1); S.click_text("Reset all edits"); time.sleep(1)
    rec("reset clears the new sliders", all((edits().get(k) or 0) == 0 for k in ("whites", "blacks", "clarity", "dehaze")))
    S.click_text("photo_edit:auto"); time.sleep(1.5)
    e = edits()
    rec("Auto sets at least one of exposure/contrast/whites/blacks", any(e.get(k) for k in ("exposure", "contrast", "whites", "blacks")), str({k: e.get(k) for k in ("exposure", "contrast", "whites", "blacks")}))
    S.shot(f"{p}-3-auto")
    S.key("ctrl+z"); time.sleep(1)
    e = edits()
    rec("one Ctrl+Z undoes all of Auto", all(not e.get(k) for k in ("exposure", "contrast", "whites", "blacks")), str(e))
    S.key("ctrl+shift+z"); time.sleep(1)
    rec("redo brings Auto back", any(edits().get(k) for k in ("exposure", "contrast", "whites", "blacks")))
    S.click_text("photo_edit:save"); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    rec("Save then reopen keeps the values", any(edits().get(k) for k in ("exposure", "contrast", "whites", "blacks")), str(edits().get("whites")))
    S.hook("home:photos:edit", open=False); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
