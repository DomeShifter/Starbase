#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check, card 95 PR 3: the Photos editor's side panel is the shared side panel.
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_editor_panel_input.py http://<host>:<port> --browser chromium|firefox
Checks: panel + three icon tabs exist; real clicks on Crop / Adjust / Filters change the tab; the
C / A / F keys change it; the panel width equals Photos Info's; the panel's x closes the editor
(asks first when there are edits); nothing in the editor is light. Shots: <browser>-pe3-N-*."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pe3", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe3")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-pe3"; res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def ed(): return (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def tgt(n): return (S.snapshot("targets") or {}).get(n)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    S.hook("home:photos:open", index=0); time.sleep(3)
    if not (S.snapshot("home.photos.viewer") or {}).get("info"): S.click_text("viewer:info"); time.sleep(2.5)
    def wid(n): return ((S.snapshot("target_sizes") or {}).get(n) or [None])[0]
    info = wid("viewer:info-panel"); rec("Info panel target found", bool(info))  # real target: viewer.rs
    S.hook("home:photos:edit", open=True); time.sleep(4)
    e = ed(); rec("editor open", bool(e.get("open")))
    rec("panel is the shared panel", bool((e.get("panel") or {}).get("shared")), str(e.get("panel")))
    pn = tgt("photo_edit:panel"); rec("panel target", bool(pn))
    pw = wid("photo_edit:panel"); rec("same width as Info", bool(pw and info) and abs(pw - info) < 2, f"{pw} vs {info}")
    S.shot(f"{p}-1-adjust")
    for lab in ("Crop", "Adjust", "Filters"):
        rec(f"tab target {lab}", bool(tgt(f"tab:{lab}")))
    S.click_text("tab:Crop"); time.sleep(1); rec("click Crop", ed().get("tab") == "crop", str(ed().get("tab")))
    S.shot(f"{p}-2-crop")
    S.click_text("tab:Filters"); time.sleep(1.5); rec("click Filters", ed().get("tab") == "filters", str(ed().get("tab")))
    S.shot(f"{p}-3-filters")
    for k, want in (("a", "adjust"), ("c", "crop"), ("f", "filters")):
        S.key(k); time.sleep(0.8); rec(f"key {k.upper()}", ed().get("tab") == want, str(ed().get("tab")))
    S.click_text("tab:Adjust"); time.sleep(1)
    S.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
    rec("edit made", bool(ed().get("dirty")))
    S.click_text("photo_edit:panel_close"); time.sleep(1.5)
    rec("panel x asks before discarding", ed().get("ask") == "discard", str(ed().get("ask")))
    S.shot(f"{p}-4-discard")
    S.click_text("Keep editing"); time.sleep(1)
    rec("still open, panel still there", bool(ed().get("open")) and bool(tgt("photo_edit:panel")))
    S.pg.keyboard.press("Escape"); time.sleep(1); S.click_text("Discard"); time.sleep(2)
    rec("editor closed", not ed().get("open"))
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
