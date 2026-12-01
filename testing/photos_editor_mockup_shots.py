#!/usr/bin/env python3
# Last updated: 2026-12-01T18:17:18Z
"""Card 97 mockup gate: open the photo editor's Adjust tab on the first seed-gps photo and take one shot at
1280x800, 960x720 and 640x720 (the mockup sizes), for a side-by-side with ~/.cache/mockups/card97-editor.
Fails if the editor or its panel is missing. Usage: photos_editor_mockup_shots.py <url> --browser chromium|firefox"""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe97m", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/b97p0")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    S.click_text("tab:Adjust"); time.sleep(1)
    for w, h in ((1280, 800), (960, 720), (640, 720)):
        S.pg.set_viewport_size({"width": w, "height": h}); time.sleep(2)
        rec(f"{w}: editor panel present", bool(tgt("photo_edit:panel")))
        rec(f"{w}: contrast slider present", bool(tgt("photo_edit:slider:contrast")))
        S.shot(f"{br}-live-{w}")
    S.close()
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
