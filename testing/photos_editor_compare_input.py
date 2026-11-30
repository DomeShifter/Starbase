#!/usr/bin/env python3
# Last updated: 2026-11-30T06:08:53Z
"""Real-input check, card 95 PR 6 (Photos editor: hold to compare, shortcut list).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_compare_input.py http://<host>:<port> --browser chromium|firefox
Checks: a real press-and-hold on the picture in Adjust (and Filters) sets comparing (the "Original" label is
drawn) and letting go clears it; in Crop the same press-and-drag moves the crop box and never compares;
? opens the Keyboard shortcuts dialog (snapshot ask = shortcuts), Esc closes it and leaves the editor open;
the panel's ⋯ menu has "Keyboard shortcuts" too. Shots: <browser>-pe6-N-*."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe6", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe6")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe6"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    def sz(n): return (S.snapshot("target_sizes") or {}).get(n) or [0, 0]
    def crop(): return (ed().get("edits") or {}).get("crop") or {}
    def picture_centre():
        t = tgt("photo_edit:picture")  # a target's point is already its centre
        return t[0], t[1]
    def hold(x, y, move=0):
        S._at(x, y); subprocess.run(["xdotool", "mousedown", "1"], check=True); time.sleep(0.8)
        if move:
            for i in range(1, 7): S._at(x + move * i / 6, y); time.sleep(0.1)
        state = ed().get("comparing"); S.shot(f"{p}-held")
        subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(0.8)
        return state
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    S.hook("home:photos:edit", open=True); time.sleep(4)
    rec("the picture area is a target", bool(tgt("photo_edit:picture")))
    for tab in ["Adjust", "Filters"]:
        S.click_text(f"tab:{tab}"); time.sleep(1)
        x, y = picture_centre()
        rec(f"{tab}: not comparing before the press", not ed().get("comparing"))
        rec(f"{tab}: holding the picture compares (Original shown)", bool(hold(x, y)))
        rec(f"{tab}: letting go goes back", not ed().get("comparing"))
    # Crop: a press-drag on the picture moves the box, never compares.
    S.click_text("tab:Crop"); time.sleep(1)
    S.click_text("photo_edit:ratio:1:1"); time.sleep(1)
    x, y = picture_centre(); c0 = crop()
    comparing = hold(x, y, move=40)
    rec("Crop: holding and dragging never compares", not comparing)
    rec("Crop: the drag moves the crop box", crop() != c0, f"{c0.get('l')} -> {crop().get('l')}")
    # The ? list.
    S.key("question"); time.sleep(0.8)
    rec("? opens the shortcut list", ed().get("ask") == "shortcuts")
    rec("the list is a target", bool(tgt("photo_edit:shortcuts")))
    S.shot(f"{p}-list")
    S.key("Escape"); time.sleep(0.8)
    rec("Esc closes the list and the editor stays open", ed().get("ask") is None and bool(ed().get("loaded")))
    S.click_text("photo_edit:menu"); time.sleep(0.8)
    S.click_text("Keyboard shortcuts"); time.sleep(0.8)
    rec("the ⋯ menu's Keyboard shortcuts opens it too", ed().get("ask") == "shortcuts")
    S.key("Escape"); time.sleep(0.5)
    # The other keys on the list.
    for k, tab in [("a", "adjust"), ("f", "filters"), ("c", "crop")]:
        S.key(k); time.sleep(0.6); rec(f"key {k} opens the {tab} tab", ed().get("tab") == tab, str(ed().get("tab")))
    a0 = (ed().get("edits") or {}).get("angle") or 0; r0 = (ed().get("edits") or {}).get("rot90") or 0
    S.key("r"); time.sleep(0.6); rot = (ed().get("edits") or {}).get("rot90") or 0; rec("R rotates", rot != r0, str(rot))
    S.key("h"); time.sleep(0.6); rec("H flips", bool((ed().get("edits") or {}).get("flip_h")), str((ed().get("edits") or {}).get("flip_h")))
    S.key("ctrl+z"); time.sleep(0.6); rec("Ctrl+Z undoes the flip", not (ed().get("edits") or {}).get("flip_h"))
    S.key("ctrl+shift+z"); time.sleep(0.6); rec("Ctrl+Shift+Z redoes it", bool((ed().get("edits") or {}).get("flip_h")))
    S.hook("home:photos:edit", open=False); time.sleep(1)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
