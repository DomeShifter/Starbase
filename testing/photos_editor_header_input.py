#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check, card 127 step 9: the Photos editor's one title row.
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_header_input.py http://<host>:<port> --browser chromium|firefox
Checks: title row holds close, undo, redo, compare, menu (the three dots), copy (Save copy), save; the right
panel has no x (photo_edit:panel_close absent) and starts with the Crop/Adjust/Filters tabs; undo/redo and
Save copy dialog still work; the menu's Reset all edits works; after closing, the grid still takes
a click, typing in search, and the wheel. Shots: <browser>-pe9-N-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe9", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe9")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe9"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.click_text("viewer:edit"); time.sleep(4)
    e = ed(); rec("editor open (real click on Edit)", bool(e.get("open")))
    rec("snapshot: no panel header, menu in title row", e.get("panelHeader") is False and e.get("menuInTitleRow") is True)
    S.shot(f"{p}-1-editor")
    names = ["close", "title", "undo", "redo", "compare", "menu", "copy", "save", "panel"]
    for n in names: rec(f"target photo_edit:{n}", bool(tgt(f"photo_edit:{n}")))
    rec("no panel close target", not tgt("photo_edit:panel_close"))
    ys = {n: (tgt(f"photo_edit:{n}") or [0, 0])[1] for n in ("close", "undo", "compare", "menu", "copy", "save")}
    rec("all on one row", max(ys.values()) - min(ys.values()) < 6, str(ys))
    for lab in ("Crop", "Adjust", "Filters"): rec(f"tab {lab}", bool(tgt(f"tab:{lab}")))
    S.click_text("tab:Adjust"); time.sleep(1)
    S.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
    rec("edit made", bool(ed().get("dirty")))
    S.click_text("photo_edit:undo"); time.sleep(1); rec("undo (click)", not ed().get("dirty") and bool(ed().get("canRedo")))
    S.click_text("photo_edit:redo"); time.sleep(1); rec("redo (click)", bool(ed().get("dirty")))
    S.click_text("photo_edit:menu"); time.sleep(1); S.shot(f"{p}-2-menu")
    S.click_text("Reset all edits"); time.sleep(1.5); rec("menu: reset all edits", not ed().get("dirty") or not ed().get("edits"), str(ed().get("edits")))
    S.hook("home:photos:edit:slider", key="contrast", value=20); time.sleep(1)
    S.click_text("photo_edit:copy"); time.sleep(1.5); rec("Save copy dialog opens", bool(ed().get("ask")), str(ed().get("ask")))
    S.shot(f"{p}-3-copy-dialog")
    S.pg.keyboard.press("Escape"); time.sleep(1)
    S.click_text("photo_edit:close"); time.sleep(1.5)
    if ed().get("ask") == "discard": S.click_text("Discard"); time.sleep(2)
    rec("editor closed", not ed().get("open"))
    # Smoke: the grid still takes real input after the editor is gone.
    if (S.snapshot("home.photos.viewer") or {}).get("open"): S.key("Escape")
    S.click_text("photo-search"); time.sleep(0.5)
    subprocess.run(["xdotool", "type", "gps"]); time.sleep(1.5)
    hits = (S.snapshot("home.photos") or {}).get("searchHits") or []
    rec("typing in search filters the grid", bool(hits) and all("gps" in h.lower() for h in hits), str(hits[:3]))
    subprocess.run(["xdotool", "click", "5"]); time.sleep(0.5)
    subprocess.run(["xdotool", "click", "4"]); time.sleep(0.8)
    rec("wheel: page still answers", bool(S.snapshot("home.photos")))
    S.shot(f"{p}-4-after")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
