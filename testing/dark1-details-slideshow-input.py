#!/usr/bin/env python3
"""Real-input check: dark Drive Details dialog + Photos Slideshow at 640 px wide (PR dark1).

  python3 testing/dark1-details-slideshow-input.py <base-url> [--browser chromium|firefox]   (ships itself to the browser box)

 (1) Drive, dark, 1280 wide: right-click a file > Details. Shot details-dark. LOOK: Type, Owner, Size,
     Your access values are as readable as their labels.
 (2) Photos, 640 wide: main grid shot (Slideshow lives in the toolbar menu there), then an album with a
     long name holding the seeded pictures. Targets album:slideshow/share/add/more must sit inside 640;
     a real click on Slideshow must start the viewer playing. Shots photos-640, album-640.
Needs pictures: python3 -I testing/seed.py --url <base> --password <pw> --set types first (indexes them in Photos).
"""
import os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def find(d, key):
    if isinstance(d, dict):
        if key in d:
            return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None:
                return r
    return None


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    fails = []

    def ok(n, c, d=""):
        print(("PASS " if c else "FAIL ") + f"[{br}] {n}" + ("" if c else f" ({str(d)[:200]})"), flush=True)
        if not c: fails.append(n)

    tag = f"dk{int(time.time())}"
    with ui.Session(br, base=base, theme="dark") as s:
        s.sign_in("ada"); s.open("drive"); time.sleep(2)
        time.sleep(3)
        s.click_text("item:Sample doc.docx", button=3)  # house targets, never pixel positions
        s.click_text("Details")
        ok("details open", bool(s.wait_for(lambda: (s.snapshot().get("targets") or {}).get("Close"), secs=8)))
        s.shot(f"{br}-details-dark")
    with ui.Session(br, base=base) as s:
        s.sign_in("ada"); s.open("drive"); time.sleep(2)
        s.hook("home:photos", on=True); time.sleep(3)
        s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
        s.hook("home:photos:enable"); time.sleep(3); s.hook("home:photos:sub", on=True); time.sleep(8)  # state set-up (no target on that button): turn Photos on for this folder
        s.shot(f"{br}-photos-640")
        name = f"Summer holiday in the Lake District {tag}"
        s.hook("home:photos:select", all=True)
        s.hook("home:photos:album:new", name=name); time.sleep(2)
        s.hook("home:photos:album:add", album=name); time.sleep(2)
        s.hook("home:photos:tab", tab="albums"); time.sleep(2)
        s.hook("home:photos:album:open", album=name); time.sleep(3)
        tg = lambda n: (s.snapshot().get("targets") or {}).get(n)  # noqa: E731
        s.wait_for(lambda: tg("album:slideshow"), secs=10)
        for t in ("album:slideshow", "album:share", "album:add", "album:more"):
            r = tg(t)
            ok(f"{t} inside 640", bool(r) and 0 <= r[0] <= 640, r)
        s.shot(f"{br}-album-640")
        r = tg("album:slideshow")
        if r:
            s.click_xy(r[0], r[1])
            ok("slideshow plays", s.wait_for(lambda: (find(s.snapshot(), "viewer") or {}).get("playing"), secs=8))
            s.shot(f"{br}-album-640-slideshow")
    print("ALL PASS" if not fails else f"FAILED: {fails}", flush=True)
    return 1 if fails else 0


if __name__ == "__main__":
    if "--remote" in sys.argv:
        sys.exit(main())
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/dark1-in", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))
