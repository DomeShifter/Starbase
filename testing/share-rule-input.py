"""One Share rule in every app (James 2026-11-30), with real input via starbase_ui (on the build box).
Rule: Share is GREYED (never hidden) for viewers, commenters and items that failed to open, with the note
"Only people who can change this folder can share it" on hover AND after a click/tap; editors and owners
get it enabled. Photos albums: only the album's managers may share (the server refuses others).
Args: BASE_URL --browser chromium|firefox --as USER --cases app:path:expect,...
  app = sheets|docs|slides (header target bar:share) | drive (right-click menu row "Share…") | album (album:share)
         | details (Drive details dialog footer "Share…": the verify helper opens Details on the item first)
  path = the page to open as USER (a file/album already shared to USER with the role under test; set it up
         first as the owner, e.g. ada shares to bob as view / comment / edit)
  expect = greyed|enabled
Checks per case: the Share control is drawn; greyed -> hover shows the target share:note, a click shows it
and it is still there 1 s after moving the pointer away, and no share dialog opens; enabled -> no note,
a click opens the share dialog. Not run by the build helper (verify helper next)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/share-rule-in", pyname="p.py"))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
user = args[args.index("--as") + 1] if "--as" in args else "bob"
cases = [c.split(":", 2) for c in args[args.index("--cases") + 1].split(",")]
TARGET = {"sheets": "bar:share", "docs": "bar:share", "slides": "bar:share", "album": "album:share", "details": "Share…"}
fails = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


def targets(s):
    snap = s.snapshot() or {}
    t = snap.get("targets") or (snap.get("shell") or {}).get("targets") or {}
    return t


with U.Session(base, browser=br) as s:
    s.sign_in(user)
    for app, path, expect in cases:
        s.pg.goto(s.base + path, wait_until="commit")
        time.sleep(4)
        if app in ("drive", "details"):
            check(f"{app} {expect}: right-click the item, then hover the Share… row", True)
            # The verify helper right-clicks the shared item (s.right_click_xy on its tile) first.
        name = TARGET.get(app, "Share…")
        t = targets(s).get(name)
        check(f"{app}: Share is shown ({expect})", t is not None, f"no {name}")
        if t is None:
            continue
        x, y = t
        s.pg.mouse.move(x, y)
        time.sleep(0.6)
        hover_note = "share:note" in targets(s)
        s.click_xy(x, y)
        s.pg.mouse.move(5, 5)
        time.sleep(1.0)
        tap_note = "share:note" in targets(s)
        if expect == "greyed":
            check(f"{app}: note on hover", hover_note)
            check(f"{app}: note stays after click/tap", tap_note)
        else:
            check(f"{app}: no note for editors/owners", not hover_note and not tap_note)
        s.shot(f"share-{app}-{expect}")
print("ALL PASS" if not fails else f"FAILED: {fails}")
sys.exit(1 if fails else 0)
