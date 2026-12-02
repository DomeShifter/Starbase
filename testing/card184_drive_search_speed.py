#!/usr/bin/env python3
# Last updated: 2026-12-02T10:37:39Z
"""Card 184: Drive search stays quick on an account with ~33,000 files (real keys, Chromium + Firefox, 1280x720).
Run (from a worktree, test server up):  python3 testing/card184_drive_search_speed.py --testn N [--baseline]
Setup (local side, before the browsers): 33,000 small files ada/C184/dNNNN/fNNNNN.txt (3,300 folders) are made
straight in the test server's data dir on CT105 (no HTTP uploads), then the page lists them.
Checks per browser (dark Drive via the account switch):
 1. Click the search box (target 'workspace:search') and type 'f07' with real keys 30 ms apart.
 2. The page answers again (a page round-trip) within 1 s of the last key; time is printed (cap 90 s).
 3. The box holds exactly 'f07' (home.search), home.search_stats.matches[1] == 1000, at most shown_cap files listed,
    and target 'home:search_more' ("Showing the first 300 of N matches") exists.
 4. Type '9' (search 'f079'): 100 matches, no 'home:search_more'.
 5. Smoke: wheel-scroll the results (a row moves up), click a row (it is selected).
--baseline (origin/main, which has no search_stats): only step 1-2 timing is recorded, plus whether the box holds f07.
Every check that compares nothing FAILS. Exit 1 on any FAIL."""
import argparse
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FILES, PER = 33_000, 10
ROOT = "ada/C184"


def make_files(testn):
    """33,000 files in 3,300 folders, written by one shell loop inside CT105 (seconds, not 33k uploads)."""
    data = f"/srv/build/testdata/sstest{testn}/data/{ROOT}"
    sh = (f"rm -rf {data}; mkdir -p {data} && cd {data} && for d in $(seq -w 0 {FILES // PER - 1}); do mkdir d$d; "
          f"for j in $(seq 0 {PER - 1}); do i=$((10#$d*{PER}+j)); printf x > d$d/f$(printf %05d $i).txt; done; done; "
          f"find {data} -type f | wc -l")
    host = next(ln.split("=", 1)[1].strip() for ln in (Path.home() / ".claude/tools/starsheets-testserver.sh").read_text().splitlines() if ln.startswith("HOST="))
    out = subprocess.run(["ssh", host, f"pct exec 105 -- bash -c '{sh}'"], capture_output=True, text=True)
    n = int((out.stdout.strip() or "0").splitlines()[-1])
    assert n == FILES, f"made {n} files, wanted {FILES}: {out.stderr[-300:]}"
    print(f"made {n} files under {ROOT}", flush=True)


def check(browser, testn, baseline):
    res = []

    def ok(name, cond, detail=""):
        res.append(bool(cond)); print(f"{'PASS' if cond else 'FAIL'} [{browser}] {name} {'' if cond else detail}", flush=True)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.pg.goto(s.base + "/", wait_until="commit")
        s.pg.wait_for_function("document.readyState !== 'loading'", timeout=60_000)
        s.pg.evaluate("localStorage.setItem('starbase_drive_dark', '1')")  # Drive dark (not the browser scheme)
        t_open = time.time()
        s.open("drive")
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        ok("Drive opens with 33k files (search box there)", s.wait_for(lambda: tg().get("workspace:search"), secs=120), sorted(tg())[:8])
        print(f"TIMING [{browser}] Drive ready {round(time.time() - t_open, 1)} s after open", flush=True)
        s.hook("home:refresh")
        # the whole account is listed before typing (else the search would be fast because nothing is loaded)
        total = s.wait_for(lambda: (s.pg.evaluate("fetch('api/files').then(r => r.json()).then(j => j.files.length)") or 0) >= FILES, secs=60)
        ok(f"server lists >= {FILES} files", total)
        time.sleep(3)
        files = lambda: [f for f in (s.snapshot("home.files") or []) if f.get("rect")]  # noqa: E731
        s.click_text("workspace:search")
        subprocess.run(["xdotool", "type", "--delay", "30", "f07"], check=True)
        t_last = time.time()
        try:
            s.pg.wait_for_function("1", timeout=90_000)
            answered = time.time() - t_last
        except Exception:  # noqa: BLE001
            answered = None
        print(f"TIMING [{browser}{' main' if baseline else ''}] page answered {answered if answered is None else round(answered, 2)} s after the last key", flush=True)
        if answered is None:
            ok("page answers within 90 s", False, "still frozen after 90 s")
            return False
        # poll the small search_stats (home.files is ~33k entries: polling it every 0.1 s slows the page it measures)
        stats = lambda: s.snapshot("home.search_stats") or {}  # noqa: E731
        got = s.wait_for(lambda: (stats().get("matches") or [0, 0])[1] == 1000, secs=90, every=0.1) if not baseline else \
            s.wait_for(lambda: len(files()) > 0 and all("f07" in f["name"] for f in files()), secs=90, every=0.1)
        shown = time.time() - t_last
        ok("every listed file holds 'f07'", files() and all("f07" in f["name"] for f in files()), [f["name"] for f in files()][:5])
        print(f"TIMING [{browser}{' main' if baseline else ''}] results shown {round(shown, 2)} s after the last key", flush=True)
        text = s.snapshot("home.search")
        s.shot(f"{browser}-f07")
        if baseline:
            ok("box holds 'f07'", text == "f07", repr(text))
            ok("results shown", got, len(files()))
            return all(res)
        ok("key answered within 1 s", answered <= 1.0, f"{answered:.2f}s")
        ok("results within 2 s of the last key", got and shown <= 2.0, f"{shown:.2f}s")
        ok("box holds 'f07'", text == "f07", repr(text))
        st = s.snapshot("home.search_stats") or {}
        ok("1000 file matches", (st.get("matches") or [0, 0])[1] == 1000, st)
        ok("at most shown_cap files listed", st.get("shown_cap") and 0 < len(s.snapshot("home.files") or []) <= st["shown_cap"], (len(s.snapshot("home.files") or []), st))
        ok("'Showing the first 300' line", s.wait_for(lambda: tg().get("home:search_more"), secs=3), sorted(tg())[:5])
        # card 184 (2): frames drawn while results show do no search work again (runs stays put).
        r0 = (s.snapshot("home.search_stats") or {}).get("runs")
        time.sleep(2.0)
        r1 = (s.snapshot("home.search_stats") or {}).get("runs")
        ok("idle frames do not search again", r0 is not None and r0 == r1, (r0, r1))
        # smoke: wheel-scroll the results, then click a row. Positions come from the grid's own targets
        # (drawn this pass), not home.files rects, which keep the last spot a tile was drawn at.
        rows = lambda: {k: v for k, v in tg().items() if k.startswith("item:") and "f07" in k and 120 < v[1] < 700}  # noqa: E731
        r0 = rows()
        if not r0:
            ok("smoke: rows to scroll", False, sorted(tg())[:8])
        else:
            name, (_, y0) = min(r0.items(), key=lambda kv: kv[1][1])
            s._at(700, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"], check=True); time.sleep(1.0)
            y1 = (tg().get(name) or [None, None])[1]
            ok("smoke: wheel scrolls the results", y1 is None or y1 < y0 - 20, (name, y0, y1))
            s.shot(f"{browser}-f07-scrolled")
            r1 = rows()
            if not r1:
                ok("smoke: rows after scroll", False, "no rows drawn")
            else:
                _, (x, y) = min(r1.items(), key=lambda kv: abs(kv[1][1] - 450))  # a fully shown row, not one clipped under the header
                s.click_xy(x, y)
                ok("smoke: click selects a row", s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= 1, secs=4), s.snapshot("home.selected"))
        s.click_text("workspace:search")
        s.key("End"); subprocess.run(["xdotool", "type", "--delay", "30", "9"], check=True)
        t9 = time.time()
        got9 = s.wait_for(lambda: ((s.snapshot("home.search_stats") or {}).get("matches") or [0, 0])[1] == 100, secs=10, every=0.1)
        print(f"TIMING [{browser}] f079 results {round(time.time() - t9, 2)} s after the key", flush=True)
        ok("typing '9': box holds 'f079' (smoke: typing)", s.snapshot("home.search") == "f079", repr(s.snapshot("home.search")))
        ok("'f079': 100 matches", got9, s.snapshot("home.search_stats"))
        ok("'f079': no 'Showing the first' line", not tg().get("home:search_more"), "line still there")
        s.shot(f"{browser}-f079")
        if browser == "chromium":  # design: the same results in the light theme
            s.pg.evaluate("localStorage.setItem('starbase.scheme', 'light')")
            s.pg.reload(wait_until="commit")
            s.open("drive")
            ok("light: Drive opens", s.wait_for(lambda: tg().get("workspace:search"), secs=120), sorted(tg())[:8])
            s.click_text("workspace:search")
            subprocess.run(["xdotool", "type", "--delay", "30", "f07"], check=True)
            ok("light: f07 results", s.wait_for(lambda: (stats().get("matches") or [0, 0])[1] == 1000, secs=30, every=0.2), stats())
            s.shot(f"{browser}-f07-light")
    return all(res) and bool(res)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--baseline", action="store_true")
    parser.add_argument("--no-make", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        if not args.no_make:
            make_files(args.testn)
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card184"))
        sys.exit(ship_and_run(__file__, [a for a in sys.argv[1:] if a != "--no-make"], "/tmp/starbase-card184", env="set -o pipefail &&", shots_to=shots))
    Path("shots").mkdir(exist_ok=True)
    ok = []
    for b in ("chromium", "firefox"):
        try:
            ok.append(check(b, args.testn, args.baseline))
        except Exception as e:  # noqa: BLE001
            print(f"FAIL [{b}] exception: {e!r}", flush=True); ok.append(False)
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
