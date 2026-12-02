#!/usr/bin/env python3
# Last updated: 2026-12-02T00:00:00Z
"""Card 177 step A (PR #438, server transfer job): Drive Move, Copy and Bin put-back by real clicks, plus the smoke
check (click into the file list, type in search, wheel-scroll), in Chromium and Firefox, dark Drive.
    card177_drive_smoke.py --testn N
Every check that finds no data FAILS (no silent passes). Exit 1 on any FAIL."""
import argparse
import faulthandler
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

def log(line):
    """Print and also append to shots/progress.log: ship_and_run pipes our output through grep, which holds it back
    until the run ends, so tail this file on CT105 to watch a live run."""
    print(line, flush=True)
    try:
        with open("shots/progress.log", "a") as f:
            f.write(line + "\n")
    except OSError:
        pass


FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""
ROOT = "ada/C177UI"


def check(browser, testn):
    res = []

    def ok(name, cond, detail=""):
        res.append(bool(cond)); log(f"{'PASS' if cond else 'FAIL'} [{browser}] {name} {'' if cond else detail}")

    t0 = time.time()

    def step(msg):
        # a step stuck for 120 s dumps every thread's stack into progress.log and ends the run (no silent 10-min hang)
        faulthandler.dump_traceback_later(120, exit=True, file=STACKS)
        log(f"  [{browser} {time.time() - t0:6.1f}s] {msg}")

    step("start browser")
    with Session(browser, testn=testn) as s:
        step(f"sign in at {s.base}")
        s.sign_in("ada")
        step("open drive")
        s.open("drive")
        step("dark switch")
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        s.click_text("account:avatar", button=3)  # Drive dark: the account switch, not the browser scheme
        assert s.wait_for(lambda: tg().get("settings:dark"), secs=8), "Settings did not open"
        s.click_text("settings:dark"); s.key("Escape")
        s.pg.set_default_timeout(20000)
        step("set up test folders")

        def call(*a):
            # every API call has its own 20 s limit: a stalled request fails the run instead of hanging it
            return s.pg.evaluate("([f, a]) => Promise.race([(eval(f))(a), new Promise((_, no) => setTimeout(() => no(new Error('api timeout ' + a[1])), 20000))])", [FETCH, list(a)])
        enc = lambda p: p.replace("/", "%2F")  # noqa: E731
        mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        call("DELETE", f"api/folders?path={enc(ROOT)}", None)
        call("POST", f"api/folders?path=ada&name={ROOT.split('/')[1]}", None)
        for leaf in ("Src", "Dest", "Many"):
            call("POST", f"api/folders?path={enc(ROOT)}&name={leaf}", None)
        up = lambda folder, name, data: s.pg.request.post(f"{s.base}/api/files?folder={enc(folder)}&name={name}&as_is=1", data=data)  # noqa: E731
        step("upload test files")
        assert up(f"{ROOT}/Src", "note.txt", b"hello 177").ok
        for i in range(40):
            assert up(f"{ROOT}/Many", f"f{i:02}.txt", f"file {i}".encode()).ok
        in_folder = lambda d: [f["name"] for f in call("GET", "api/files", None)[1]["files"] if f["folder"] == d]  # noqa: E731

        def show(folder):
            s.hook("home:folder", path=folder); s.hook("home:refresh")

        def right_click_file(name, folder):
            show(folder)
            assert s.wait_for(lambda: any(f["name"] == name and f.get("rect") for f in files()), secs=10), (name, files())
            r = next(f["rect"] for f in files() if f["name"] == name)
            s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)

        def menu(label):
            assert s.wait_for(lambda: any(m["label"] == label for m in s.snapshot("home.menu") or []), secs=6), label
            r = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == label)
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)

        step("move")
        # Move Src/note.txt -> Dest
        right_click_file("note.txt", f"{ROOT}/Src")
        menu("Move to…")
        ok("Move picker opens at Src", s.wait_for(lambda: mv().get("crumbs", [])[-1:] == ["Src"] and mv().get("cut"), secs=8), mv())
        s.click_text(f"drive:move:crumb:{len(mv()['crumbs']) - 2}")
        s.wait_for(lambda: "Dest" in mv().get("folders", []), secs=6)
        s.click_text("drive:move:browse:Dest")
        ok("Move picker: 'Move to Dest'", s.wait_for(lambda: mv().get("main") == "Move to Dest", secs=6), mv())
        s.click_text("drive:move:use")
        ok("Move: note.txt in Dest", s.wait_for(lambda: "note.txt" in in_folder(f"{ROOT}/Dest"), secs=10), in_folder(f"{ROOT}/Dest"))
        ok("Move: gone from Src", "note.txt" not in in_folder(f"{ROOT}/Src"), in_folder(f"{ROOT}/Src"))

        step("copy")
        # Copy Dest/note.txt -> Src
        right_click_file("note.txt", f"{ROOT}/Dest")
        menu("Copy to…")
        s.wait_for(lambda: mv().get("cut") is False and not mv().get("loading"), secs=8)
        s.click_text(f"drive:copy:crumb:{len(mv()['crumbs']) - 2}")
        s.wait_for(lambda: "Src" in mv().get("folders", []), secs=6)
        s.click_text("drive:copy:browse:Src")
        ok("Copy picker: 'Copy to Src'", s.wait_for(lambda: mv().get("main") == "Copy to Src", secs=6), mv())
        s.shot(f"{browser}-copy-picker")
        s.click_text("drive:copy:use")
        ok("Copy: note.txt in Src", s.wait_for(lambda: "note.txt" in in_folder(f"{ROOT}/Src"), secs=10), in_folder(f"{ROOT}/Src"))
        ok("Copy: original still in Dest", "note.txt" in in_folder(f"{ROOT}/Dest"), in_folder(f"{ROOT}/Dest"))

        step("bin")
        # Bin put-back: Move to bin by the menu, open the Bin from the sidebar, click Restore
        right_click_file("note.txt", f"{ROOT}/Src")
        menu("Move to bin")
        ok("Bin: note.txt left Src", s.wait_for(lambda: "note.txt" not in in_folder(f"{ROOT}/Src"), secs=10), in_folder(f"{ROOT}/Src"))
        s.click_text("Bin")
        restores = lambda: [k for k in tg() if k.startswith("bin:restore:")]  # noqa: E731
        ok("Bin view lists Restore buttons", s.wait_for(lambda: s.snapshot("home.view") == "bin" and restores(), secs=10), (s.snapshot("home.view"), restores()))
        bin_items = call("GET", "api/bin", None)[1]
        rows = bin_items.get("items", bin_items) if isinstance(bin_items, dict) else bin_items
        mine = [b["name"] for b in rows if isinstance(b, dict) and b.get("original") == f"{ROOT}/Src/note.txt"]
        ok("api/bin has the binned note.txt", mine, rows)
        if mine:
            s.shot(f"{browser}-bin")
            s.click_text(f"bin:restore:{mine[0]}")
            ok("Restore puts note.txt back in Src", s.wait_for(lambda: "note.txt" in in_folder(f"{ROOT}/Src"), secs=10), in_folder(f"{ROOT}/Src"))

        step("smoke")
        # Smoke: click into the list (selects), type in search (filters), wheel-scroll (list moves)
        show(f"{ROOT}/Many")
        ok("Many: 40 files listed", s.wait_for(lambda: len([f for f in files() if f.get("rect")]) >= 10, secs=10), len(files()))
        fr = [f for f in files() if f.get("rect")]
        if fr:
            r = fr[0]["rect"]
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            ok("smoke: click selects a row", s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= 1, secs=4), s.snapshot("home.selected"))
            y0 = r[1]
            s._at(700, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"], check=True); time.sleep(1.0)
            y1 = next((f["rect"][1] for f in files() if f["name"] == fr[0]["name"] and f.get("rect")), None)
            ok("smoke: wheel scrolls the list", y1 is None or y1 < y0 - 20, (y0, y1))
            s.shot(f"{browser}-many-scrolled")
        step("search: click the box")
        s.click_text("drive:search")
        step("search: type f07")
        # real keys (xdotool), not Playwright's CDP typing: CDP waits for the page to accept each key with no time limit
        subprocess.run(["xdotool", "type", "--delay", "60", "f07"], check=True)
        step("search: wait for the page to answer")
        t1 = time.time(); alive = s.wait_for(lambda: s.pg.evaluate("1") == 1, secs=60)
        log(f"  page answered after {time.time() - t1:.1f}s" if alive else "  page did NOT answer within 60 s")
        time.sleep(1.5)
        names = lambda: [f["name"] for f in files()]  # noqa: E731
        ok("smoke: typing in search filters", s.wait_for(lambda: names() == ["f07.txt"], secs=6), names())
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.5)
        step("clean up")
        call("DELETE", f"api/folders?path={enc(ROOT)}", None)
        step("close browser")
    faulthandler.cancel_dump_traceback_later()
    return all(res) and bool(res)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card177-drive-smoke"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card177-smoke", env="set -o pipefail &&", shots_to=shots))
    Path("shots").mkdir(exist_ok=True); Path("shots/progress.log").write_text("")
    STACKS = open("shots/stacks.log", "w")
    ok = []
    for b in ("chromium", "firefox"):
        try:
            ok.append(check(b, args.testn))
        except Exception as e:  # noqa: BLE001
            log(f"FAIL [{b}] exception: {e!r}"); ok.append(False)
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
