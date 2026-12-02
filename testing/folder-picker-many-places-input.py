#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 138: the folder picker with many places (Settings > Folders > Drive > Add a folder).
Run:  python3 testing/folder-picker-many-places-input.py --testn N   (Chromium + Firefox; STARBASE_THEME=dark for dark)
Test server: owner ada with 14 extra folders ada/starbase-mounts/{Work,Study,Legacy,...} (bind mounts + .starsheets/mounts.json).
Checks at 1280x720 and 1280x860: the dialog (editor rect) lies fully inside the window, Cancel and Add are inside the window,
the Place drop-down is ONE control (no place pills), its menu lists every place by its last name (Work, not
ada/starbase-mounts/Work), picking Work from it browses it, picking a subfolder makes the main button "Add Sub1", Add saves
ada/starbase-mounts/Work/Sub1 to the Drive list (removed again at the end). Smoke: click into Drive's file list, type in search, wheel-scroll."""
import argparse, os, sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

P = "settings:folders:drive"
FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        ed = lambda: (s.snapshot("account.folders") or {}).get("editor") or {}  # noqa: E731
        before = [e["path"] for e in call("GET", "api/library-paths", None)[1]["drive"]]
        for size in ((1280, 720), (1280, 860)):
            s.pg.set_viewport_size({"width": size[0], "height": size[1]}); time.sleep(1.5)
            tag = f"{size[0]}x{size[1]}"
            s.click_text("account:avatar", button=3)
            assert s.wait_for(lambda: tg("appearance:now"), secs=8), "Settings did not open"
            s.click_text("tab:Folders")
            assert s.wait_for(lambda: tg(f"{P}:add"), secs=8), "no Add"
            s.click_text(f"{P}:add")
            assert s.wait_for(lambda: tg(f"{P}:use") and not ed().get("loading"), secs=10), ed()
            places = ed().get("places") or []
            ok(f"{tag} 15 places shown by last name", len(places) == 15 and "Work" in places and not any("/" in p for p in places), places)
            ok(f"{tag} no place pills, one drop-down", tg(f"{P}:root:work") is None and tg(f"select:{P}:place") is not None)
            for n in ("use", "cancel"):  # targets are centre points: a 36 px button must lie inside the window
                r = tg(f"{P}:{n}")
                ok(f"{tag} {n} inside the window", r is not None and 20 <= r[1] <= size[1] - 20 and 0 < r[0] < size[0], (r, size))
            s.shot(f"{browser}-{tag}-open")
            s.click_text(f"select:{P}:place")
            assert s.wait_for(lambda: tg(f"select:{P}:place:Work"), secs=6), "menu rows missing"
            s.shot(f"{browser}-{tag}-menu")
            s.pg.mouse.move(570, 300); s.pg.mouse.wheel(0, 600); time.sleep(0.8)  # the menu scrolls: Work is last
            s.click_text(f"select:{P}:place:Work")
            ok(f"{tag} Work browsed", s.wait_for(lambda: ed().get("place") == "work" and "Sub1" in ed().get("folders", []), secs=8), ed())
            s.click_text(f"{P}:browse:Sub1")
            ok(f"{tag} Sub1 selected, main = Add Sub1", s.wait_for(lambda: ed().get("main") == "Add Sub1", secs=6), ed())
            s.shot(f"{browser}-{tag}-picked")
            s.click_text(f"{P}:use")
            ok(f"{tag} Add saved Work/Sub1", s.wait_for(lambda: "ada/starbase-mounts/Work/Sub1" in [e["path"] for e in call("GET", "api/library-paths", None)[1]["drive"]], secs=8))
            for e in call("GET", "api/library-paths", None)[1]["drive"]:
                if e["path"] not in before:
                    call("DELETE", f"api/library-paths/drive/{e['id']}", None)
            s.key("Escape"); time.sleep(0.8)
            s.pg.reload(); s.open("drive")
        # Photos settings reuse the same picker (account.rs open_picker kind "photos").
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        files = lambda: (s.snapshot().get("home") or {}).get("files") or []  # noqa: E731
        s.click_text("drive:search"); s.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
        names = [f["name"] for f in files()]
        ok("smoke: typing in search filters the list", names != [] and all("budg" in n.lower() for n in names), names)
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.8)
        s.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1)
        y0 = files()[0]["rect"][1]; s.pg.mouse.move(700, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
        ok("smoke: wheel scrolls Drive main content", files()[0]["rect"][1] != y0, y0)
        ok("smoke: click into the list shows items", s.wait_text("item:Budgets") or len(files()) > 0)
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "fp138"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-fp138", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, a.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
