#!/usr/bin/env python3
"""Real-input check: Drive Ctrl+C then Ctrl+V on a file (real keys via xdotool), Chromium and Firefox.
    python3 testing/drive-ctrl-v-input.py --testn N [--browser chromium|firefox] [--shots DIR]
Needs at least one file in the signed-in user's Drive root (testing/seed.py makes some).
Checks: clicking a file selects it; Ctrl+C puts it on Starbase's clipboard (hook home.clipboard.count == 1);
Ctrl+V adds exactly one file (home.files grows by 1). Firefox only fires a browser "paste" event when the
computer's clipboard has text, so this is the case that broke (card #36).
"""
import os, sys, time
def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1]) if "--testn" in argv else 0
    fails = []
    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)
    targets = lambda s: s.snapshot().get("targets") or {}
    nfiles = lambda s: len(s.snapshot("home.files") or [])
    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in()
        s.open("drive")
        s.wait_for(lambda: nfiles(s) > 0, secs=20)
        names = {f.get("name") for f in (s.snapshot("home.files") or [])}
        k = next((k for k in targets(s) if k.startswith("item:") and k[5:] in names), None)
        check("a file is shown", bool(k), f"target={k}")
        if not k:
            sys.exit(1)
        c = targets(s)[k]
        s.click_xy(c[0], c[1])  # the first click can just focus the page: click again (slowly, not a double-click)
        time.sleep(1.5)
        s.click_xy(c[0], c[1])
        check("file selected", s.wait_for(lambda: (s.snapshot("home.selected") or 0) == 1, secs=5), f"selected={s.snapshot('home.selected')}")
        s.key("ctrl+c")
        clip = s.snapshot("home.clipboard") or {}
        check("Ctrl+C", clip.get("count") == 1 and clip.get("cut") is False, f"clipboard={clip}")
        f0 = nfiles(s)
        s.key("ctrl+v")
        s.wait_for(lambda: nfiles(s) >= f0 + 1, secs=15)
        time.sleep(3)
        check("Ctrl+V pastes exactly one copy", nfiles(s) == f0 + 1, f"files {f0} -> {nfiles(s)}")
        s.shot(f"{br}-drive-ctrl-v")
    print(br, "PASS" if not fails else f"FAIL: {fails}")
    sys.exit(0 if not fails else 1)
if __name__ == "__main__":
    if "--remote" in sys.argv:
        remote(sys.argv)
    sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
    import starbase_ui
    a = sys.argv[1:]
    shots = None
    if "--shots" in a:
        i = a.index("--shots"); shots = a[i + 1]; a = a[:i] + a[i + 2:]
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/drive-ctrl-v", pyname="p.py", shots_to=shots))
