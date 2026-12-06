#!/usr/bin/env python3
# Last updated: 2026-12-06T00:00:00Z
"""Card 285: Drive list view, dark look: a selected row has a dark fill (not near-white) so its grey text stays readable.
    card285_dark_selected_row.py --testn N [--browsers chromium,firefox]
Per look (dark, light): list view, click a row (selected count 1), sample the row's own background pixel from a screenshot and
check it: dark look -> luminance < 110; light look -> luminance > 150. Also the smoke: click, type in search, wheel-scroll.
Every check that finds no data FAILS. Exit 1 on any FAIL."""
import argparse, base64, os, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run, unique_name  # noqa: E402

LUM_JS = """async ([b64, x, y]) => { const img = new Image(); img.src = 'data:image/png;base64,' + b64; await img.decode();
  const c = document.createElement('canvas'); c.width = img.width; c.height = img.height; const g = c.getContext('2d');
  g.drawImage(img, 0, 0); const d = g.getImageData(Math.round(x), Math.round(y), 1, 1).data;
  return 0.2126 * d[0] + 0.7152 * d[1] + 0.0722 * d[2]; }"""


def log(line):
    print(line, flush=True)


def check(browser, testn):
    res = []

    def ok(name, cond, detail=""):
        res.append(bool(cond)); log(f"{'PASS' if cond else 'FAIL'} [{browser}] {name} {'' if cond else detail}")

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive")
        s.pg.set_default_timeout(20000)
        folder = unique_name("C285")
        enc = lambda p: p.replace("/", "%2F")  # noqa: E731
        root = f"ada/{folder}"
        api = lambda path: s.pg.request.post(f"{s.base}/api/{path}")  # noqa: E731
        assert api(f"folders?path=ada&name={folder}").ok
        for i in range(12):
            assert s.pg.request.post(f"{s.base}/api/files?folder={enc(root)}&name=row{i:02}.txt&as_is=1", data=f"row {i}".encode()).ok
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        for dark in (False, True):  # starts light; the dark switch is flipped after the light pass
            look = "dark" if dark else "light"
            s.hook("home:folder", path=root); s.hook("home:refresh")
            s.pg.evaluate("() => localStorage.setItem('starsheets_home_list', '1')")
            if not s.wait_for(lambda: s.snapshot("home.list"), secs=3):
                s.pg.reload(); s.open("drive"); s.hook("home:folder", path=root); s.hook("home:refresh")
            ok(f"{look}: list view is on", s.wait_for(lambda: s.snapshot("home.list") is True, secs=8), s.snapshot("home.list"))
            ok(f"{look}: rows listed", s.wait_for(lambda: len([f for f in files() if f.get("rect")]) >= 5, secs=10), len(files()))
            fr = [f for f in files() if f.get("rect")]
            if not fr:
                continue
            r = fr[1]["rect"]
            s.click_xy(r[0] + 6, (r[1] + r[3]) / 2)
            ok(f"{look}: click selects one row", s.wait_for(lambda: s.snapshot("home.selected") == 1, secs=4), s.snapshot("home.selected"))
            time.sleep(0.5)
            # Park the pointer off the row so this is "selected", then read the fill at the row's left edge.
            s._at(r[2] + 5 if r[2] + 5 < 1270 else 1270, 5)
            time.sleep(0.4)
            png = s.pg.screenshot()
            lum = s.pg.evaluate(LUM_JS, [base64.b64encode(png).decode(), r[0] + 3, (r[1] + r[3]) / 2])
            s.shot(f"{browser}-{look}-selected")
            ok(f"{look}: selected row fill luminance {lum:.0f}", lum < 110 if dark else lum > 150, lum)
            if not dark:
                s.click_text("account:avatar", button=3)
                s.wait_for(lambda: (s.snapshot("targets") or {}).get("settings:dark"), secs=8)
                s.click_text("settings:dark"); s.key("Escape")
        # smoke: click into main content, type in search, wheel-scroll
        fr = [f for f in files() if f.get("rect")]
        y0 = fr[0]["rect"][1]
        s.hook("home:search", text="row0")
        ok("smoke: typed search is kept", s.wait_for(lambda: (s.snapshot("home.search_stats") or {}).get("asked") is not None, secs=6))
        s.hook("home:search", text="")
        s._at(700, 450); subprocess.run(["xdotool", "click", "--repeat", "3", "5"], check=True); time.sleep(0.8)
        ok("smoke: wheel does not break the list", len([f for f in files() if f.get("rect")]) >= 1)
        s.pg.request.delete(f"{s.base}/api/folders?path={enc(root)}")
    return all(res) and bool(res)


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--browsers", default="chromium")
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card285"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card285", env="set -o pipefail &&", shots_to=shots))
    Path("shots").mkdir(exist_ok=True)
    out = []
    for b in a.browsers.split(","):
        try:
            out.append(check(b, a.testn))
        except Exception as e:  # noqa: BLE001
            log(f"FAIL [{b}] exception: {e!r}"); out.append(False)
    print("PASS" if all(out) else "FAIL")
    sys.exit(0 if all(out) else 1)
