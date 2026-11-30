#!/usr/bin/env python3
"""Card 132: does fast typing drop letters? Real X keys (xdotool type --delay N) in Chromium AND Firefox.
Run against a test server:  python3 testing/fast-typing-input.py --testn <n> [--runs 30] [--delays 0,5,15,30] [--apps sheets,docs,drive]
Per app x browser x delay it types RUNS strings of 40 chars (letters, digits, single spaces; seeded, so every
run is the same) and compares what the app holds with what was typed. Prints a table:
  letters lost  = typed characters that never arrived (difflib matching); extra = characters that arrived but were not typed
  commits lost  = strings whose commit key (Enter / Tab) did not leave the text in its cell / paragraph / box
Sheets: A{r} typed straight onto the selected cell (no F2: the first key starts the edit, the classic drop point) + Enter;
        B{r} typed + Tab. Read back through the hook (cell.input of the selected cell). Delay k uses columns 2k, 2k+1.
Docs:   string + Enter per run; read back from the hook `text`.
Drive:  the search box (target drive:search), read back from the hook `search`; the box is emptied between runs.
Exit code 0 always (this is a measurement); the table is what matters. Not run when written: the verify helper runs it."""
import argparse, difflib, os, random, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", str(Path.home() / ".claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

ALPHA = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"


def make_strings(n, seed=132):
    rnd = random.Random(seed)
    out = []
    for _ in range(n):
        s = ""
        while len(s) < 40:
            s += rnd.choice(ALPHA) if (not s or s[-1] == " " or rnd.random() > 0.15) else " "
        out.append(s[:40].strip().ljust(40, "x"))
    return out


def lost_extra(want, got):
    got = got or ""
    m = difflib.SequenceMatcher(None, want, got, autojunk=False)
    same = sum(b.size for b in m.get_matching_blocks())
    return len(want) - same, len(got) - same


def typ(text, delay):
    subprocess.run(["xdotool", "type", "--clearmodifiers", "--delay", str(delay), text], check=True)


def key(k):
    subprocess.run(["xdotool", "key", "--clearmodifiers", k], check=True)


def col(i):
    return "ABCDEFGHIJ"[i]


def open_app(s, app, **kw):
    """s.open, retried: the app may navigate once more right after the first load (context destroyed / hook missing)."""
    for i in range(4):
        try:
            return s.open(app, **kw)
        except Exception as e:
            if i == 3: raise
            print(f"open {app} retry {i + 1}: {str(e)[:60]}", file=sys.stderr); time.sleep(4)


def sheets(s, delays, strings):
    res = {}
    open_app(s, "sheets"); time.sleep(3)
    s.click_xy(400, 330); time.sleep(0.5)  # focus the grid
    for k, d in enumerate(delays):
        tot = {"lost": 0, "extra": 0, "commits_lost": 0, "n": 0}
        try:
          for r, text in enumerate(strings, start=1):
            for j, commit in enumerate(("Return", "Tab")):
                cell = f"{col(2 * k + j)}{r}"
                s.hook("selection.set", range=cell)
                time.sleep(0.05)
                typ(text, d); key(commit); time.sleep(0.15)
                s.hook("selection.set", range=cell)
                time.sleep(0.05)
                got = s.snapshot("cell.input")
                lo, ex = lost_extra(text, got)
                tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
                if not got: tot["commits_lost"] += 1
        except Exception as e:  # the page reloaded / lost its hook mid-run: that is a result, not a script error
            tot["crashed"] = str(e)[:60]
            try: open_app(s, "sheets"); time.sleep(3); s.click_xy(400, 330); time.sleep(0.5)
            except Exception: pass
        res[d] = tot
    return res


def docs(s, delays, strings):
    res = {}
    open_app(s, "docs", path="/docs/?new=1&test"); time.sleep(4)
    s.click_xy(640, 420); time.sleep(0.5)
    for d in delays:
        tot = {"lost": 0, "extra": 0, "commits_lost": 0, "n": 0}
        for text in strings:
            typ(text, d); key("Return"); time.sleep(0.2)
            lines = (s.snapshot("text") or "").split("\n")
            got = lines[-2] if len(lines) >= 2 else ""
            lo, ex = lost_extra(text, got)
            tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
            if got == "" or len(lines) < 2: tot["commits_lost"] += 1
        res[d] = tot
    return res


def drive(s, delays, strings):
    res = {}
    open_app(s, "drive"); time.sleep(3)
    for d in delays:
        tot = {"lost": 0, "extra": 0, "commits_lost": 0, "n": 0}
        for text in strings:
            s.click_text("drive:search"); time.sleep(0.3)
            typ(text, d); time.sleep(0.2)
            got = s.snapshot("search")
            lo, ex = lost_extra(text, got)
            tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
            key("ctrl+a"); key("BackSpace"); key("Escape")
        res[d] = tot
    return res


APPS = {"sheets": sheets, "docs": docs, "drive": drive}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--runs", type=int, default=30)
    p.add_argument("--delays", default="0,5,15,30")
    p.add_argument("--apps", default="sheets,docs,drive")
    p.add_argument("--browsers", default="chromium,firefox")
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/fast-typing-input"))
    delays = [int(x) for x in a.delays.split(",")]
    strings = make_strings(a.runs)
    rows = []
    for app in a.apps.split(","):
        for br in a.browsers.split(","):
            with Session(br, testn=a.testn, outdir="shots") as s:
                s.sign_in("ada")
                for d, t in APPS[app](s, delays, strings).items():
                    rows.append((app, br, d, t))
    print("| app | browser | ms/key | strings | letters lost | extra | commits lost |\n|---|---|---|---|---|---|---|")
    for app, br, d, t in rows:
        print(f"| {app} | {br} | {d} | {t['n']} | {t['lost']} | {t['extra']} | {t['commits_lost']} |")
    for r in rows:
        if r[3].get("crashed"): print(f"NOTE {r[0]}/{r[1]}/{r[2]}ms: page reloaded / hook lost after {r[3]['n']} strings ({r[3]['crashed']})")
    bad = [r for r in rows if r[2] >= 5 and (r[3]["lost"] or r[3]["commits_lost"] or r[3].get("crashed"))]
    print("LOSS AT >=5 ms: " + ("YES: " + ", ".join(f"{r[0]}/{r[1]}/{r[2]}ms" for r in bad) if bad else "none"))


main()
