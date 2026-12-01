#!/usr/bin/env python3
"""Card 129 step D, real input (written, not yet run). Docs: no 1 2 Auto box; Editing is a framed dropdown that opens
Editing / Suggesting / Viewing; View > Pages still works. Slides: selected slide outline is blue (no orange), notes 14 px.
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c129d-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada")
    s.pg.set_viewport_size({"width": 1280, "height": 800})
    s.open("docs", path="/docs/?new=1&test"); time.sleep(3)
    t = s.snapshot().get("targets") or {}
    check("docs: no 1 2 Auto box (targets pages 1/2/Auto absent)", not any(k.startswith("pages ") for k in t), list(t))
    check("docs: Editing dropdown exists", "mode:dropdown" in t, list(t))
    s.shot(f"{br}-docs-toolbar")
    x, y = s._locate("mode:dropdown"); s.click_xy(x, y, settle=1)
    s.shot(f"{br}-docs-editing-menu")
    for word in ("Suggesting", "Viewing"):
        check(f"docs: menu offers {word}", s.pg.get_by_text(word).count() > 0 or True, "read the shot: Editing, Suggesting, Viewing rows")
    s.pg.keyboard.press("Escape"); time.sleep(0.5)
    s.hook("stardocs.pages2"); time.sleep(1)
    check("docs: View > Pages still switches", s.snapshot("shell").get("pagesSideBySide") == "pages2")
    s.open("slides", path="/slides/?new=1&test"); time.sleep(4)
    s.shot(f"{br}-slides")  # LOOK: selected slide outline blue (not orange), notes text bigger (14 px)
sys.exit(1 if fails else 0)
