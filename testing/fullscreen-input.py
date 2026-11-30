#!/usr/bin/env python3
"""Card 52 step 2: View > Full screen in Docs and Sheets, and a Slides slideshow, with real input, via
starbase_ui (on the build box). Args: BASE_URL --browser chromium|firefox [--shots DIR].
Docs and Sheets: View menu > Full screen sets document.fullscreenElement; Escape clears it.
Slides: the Slideshow button starts a show in full screen; Escape leaves both."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/fs-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def fs(s):
    return bool(s.pg.evaluate("!!document.fullscreenElement"))


def leave(s, name):
    s.key("Escape")
    ok = s.wait_for(lambda: not fs(s), secs=8)
    check(f"{name}: Escape leaves full screen", ok)


with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada")
    for app, path in (("docs", "/docs/?new=1&test"), ("sheets", "/?new=1&test")):
        s.open(app, path=path)
        time.sleep(2)
        check(f"{app}: starts not full screen", not fs(s))
        s.click_text("menu:View")
        s.click_text("Full screen")
        ok = s.wait_for(lambda: fs(s), secs=8)
        check(f"{app}: View > Full screen sets fullscreenElement", ok)
        st = s.snapshot()
        check(f"{app}: test-hook snapshot says fullscreen", st.get("fullscreen") is True or (st.get("shell") or {}).get("fullscreen") is True, st.get("fullscreen"))
        s.shot(f"{app}-fullscreen")
        leave(s, app)
    # Slides: a slideshow goes full screen from the real click and leaves with Escape.
    s.open("slides", path="/slides/?new=1&test")
    time.sleep(2)
    s.click_text("Slideshow")
    ok = s.wait_for(lambda: fs(s) and s.snapshot("showing") is True, secs=8)
    check("slides: Slideshow button starts a show in full screen", ok, s.snapshot("showing"))
    leave(s, "slides")
    ok = s.wait_for(lambda: s.snapshot("showing") is not True, secs=8)
    check("slides: the show ends with full screen", ok)

print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
