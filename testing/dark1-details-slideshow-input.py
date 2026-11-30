#!/usr/bin/env python3
"""Real-input check for the dark Details dialog + album Slideshow at 640 px (slot dark1). Not yet run.

  python3 testing/dark1-details-slideshow-input.py <base-url> [chromium|firefox ...]

 (1) Drive, dark, 1280 wide: right-click a file > Details. Shot details-dark.png. LOOK: Type, Owner,
     Size, Your access values are as readable as their labels (targets: "details tab Details").
 (2) Photos, 640 wide: open an album with pictures (seeded). Shot album-640.png. The targets
     album:slideshow / album:share / album:add / album:more all sit inside the window; click Slideshow
     and expect snapshot slideshow == true.
"""
import os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def run(browser, base):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:200]})"), flush=True)
        if not cond:
            fails.append(name)

    tag = f"dk{int(time.time())}"
    with Session(browser, base=base, outdir=f"shots/{browser}-details", size=(1280, 800)) as s:
        s.sign_in("ada"); s.open("drive")
        s.api("POST", f"api/files?name={tag}.txt&folder=ada&as_is=1", raw="hello")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        s.click_text("account:avatar", button=3)
        s.wait_for(lambda: tg("settings:dark"), secs=8); s.click_text("settings:dark"); s.key("Escape")
        s.click_text(f"{tag}.txt", button=3); s.click_text("Details")
        ok("details open", s.wait_for(lambda: tg("details tab Details"), secs=8))
        s.shot("details-dark")
    with Session(browser, base=base, outdir=f"shots/{browser}-album640", size=(640, 800)) as s:
        s.sign_in("ada"); s.open("photos")
        # needs an album with pictures: seed with testing/seed.py --set types, then make an album first.
        s.click_text("Albums")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        s.wait_for(lambda: any(k.startswith("album-card:") for k in (s.snapshot("targets") or {})), secs=15)
        card = next(k for k in (s.snapshot("targets") or {}) if k.startswith("album-card:"))
        s.click_text(card)
        s.wait_for(lambda: tg("album:slideshow"), secs=10)
        for t in ("album:slideshow", "album:share", "album:add", "album:more"):
            r = tg(t)
            ok(f"{t} inside 640", bool(r) and r[0] >= 0 and r[2] <= 640, r)
        s.shot("album-640")
        s.click_text("album:slideshow")
        ok("slideshow starts", s.wait_for(lambda: (s.snapshot() or {}).get("slideshow"), secs=8))
    return fails


if __name__ == "__main__":
    base = sys.argv[1]
    bad = [f for b in (sys.argv[2:] or ["chromium", "firefox"]) for f in run(b, base)]
    sys.exit(1 if bad else 0)
