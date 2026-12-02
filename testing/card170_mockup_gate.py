#!/usr/bin/env python3
# Last updated: 2026-12-02T10:30:00Z
"""Card 170 mockup gate: shots of mockup frames 00, 04, 06, 15 and the matching live views, side by side.
Usage: card170_mockup_gate.py URL MOCKUP_HTML [--browser chromium|firefox]
Frames (figure index in the full mockup page): 00 Photos 1280x800 (Holidays/Cornwall), 04 Drive dark 1280x800,
06 Photos 640x480 menu open, 15 Photos 1280x800 All photos. Seed first: testing/card170_seed.py.
Writes mock-<frame>.png and live-<frame>.png (put them side by side to compare) to the shots folder. A missing target is a FAIL."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    ok = []
    os.makedirs("shots", exist_ok=True)
    with Session(br, base=base, theme="dark") as s:
        s.pg.set_viewport_size({"width": 1400, "height": 1000})
        s.pg.goto("file://" + os.path.abspath("m.html")); time.sleep(2)
        for i in (0, 4, 6, 15):
            s.pg.locator("figure").nth(i).screenshot(path=f"shots/mock-{i:02d}.png")
        s.sign_in("ada")
        tg = lambda: s.snapshot("targets") or {}

        def row(p, path):
            for _ in range(15):
                # Drive names the user's own rows m:<path>; Photos names them <path>. Never Everyone's files (e:).
                rows = [k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith(":" + path) and ":row:e:" not in k]
                k = next((k for k in rows if ":row:m:" in k), rows[0] if rows else None)
                if k: return k
                time.sleep(1)
            return None

        def fclip(p):  # the folder list's own rect, so clicks never land on the header
            c, z = tg().get(f"{p}:menu:folders"), (s.snapshot("target_sizes") or {}).get(f"{p}:menu:folders")
            return (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4) if c and z else None

        def drive_open(path):
            # Same steps as card170_finish_input.py's passing Drive check: Drive at /?test, Photos tab off,
            # then open each part of ada's own (m:) tree, clicking inside the folder list's clip.
            for _ in range(15):
                if any(k.startswith("drive:tree:row:") for k in tg()): break
                time.sleep(1)
            parts = path.split("/")
            for j in range(1, len(parts)):
                part, sub = "/".join(parts[:j]), "/".join(parts[:j + 1])
                if row("drive", sub): continue
                if any(k.startswith("drive:tree:row:") and f":{part}/" in k for k in tg()): continue
                tog = next((k for k in tg() if k.startswith("drive:tree:toggle:") and k.endswith(":" + part)), None)
                tog = tog or next((k for k in tg() if k == f"drive:tree:row:m:{part}"), None) or row("drive", part)
                if tog: s.click_text(tog, clip=fclip("drive")); time.sleep(1.5)
            k = row("drive", path)
            if not k:
                print("FAIL 04 row", path, "not found", sorted(t for t in tg() if t.startswith("drive:tree:row:"))[:12]); return False
            s.click_text(k, clip=fclip("drive")); time.sleep(3)
            return True

        def live(i, app, w, h, path=None, menu=False):
            if app == "drive":
                s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(3)
                s.hook("home:photos", on=False); time.sleep(2)
                if path and not drive_open(path): ok.append(False); return
                path = None
            else:
                s.open("drive", tab="photos")
                s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(4)
            if menu:
                if "photos:menu" not in tg(): print("FAIL photos:menu target missing"); ok.append(False)
                else: s.click_text("photos:menu"); time.sleep(2)
            if path:
                for part in path.split("/")[1:]:
                    sub = path[:path.index(part) + len(part)]
                    for _ in range(8):  # the subfolders load after the parent opens
                        k = row(app, sub)
                        if k: break
                        time.sleep(1)
                    parent = path[:path.index(part) - 1]
                    # Already open (My files opens itself): a toggle click would CLOSE it.
                    if not k and not any(t.startswith(f"{app}:tree:row:") and f":{parent}/" in t for t in tg()):
                        tog = next((t for t in tg() if t.startswith(f"{app}:tree:toggle:") and t.endswith(":" + path[:path.index(part) - 1])), None)
                        tog = tog or row(app, parent)  # Drive may draw no toggle: opening the row shows its subfolders
                        if tog: s.click_text(tog); time.sleep(1.5)
                        k = row(app, sub)
                    if not k: print(f"FAIL {i:02d} row {sub} not found"); ok.append(False); return
                    s.click_text(k); time.sleep(2.5)
            s.pg.screenshot(path=f"shots/live-{i:02d}-{br}.png"); ok.append(True)
            print(f"PASS {i:02d} shot taken")

        live(0, "photos", 1280, 800, "ada/Holidays/2019/Cornwall")
        live(15, "photos", 1280, 800)
        live(6, "photos", 640, 480, menu=True)
        s.pg.evaluate("localStorage.setItem('starbase_drive_dark','1')")
        live(4, "drive", 1280, 800, "ada/Holidays")
    return 0 if ok and all(ok) else 1


if __name__ == "__main__":
    if "--remote" in sys.argv:
        sys.exit(main())
    import starbase_ui as ui
    args = sys.argv[1:]
    html = open(args.pop(1), "rb").read()
    d = os.path.expanduser("~/.cache/starbase-shots/v442")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), args, f"/tmp/c170-gate-{os.getpid()}", pyname="p.py",
                             extra={"m.html": html}, shots_to=d))
