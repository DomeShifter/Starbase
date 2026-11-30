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


POS = {}  # (app, browser, delay) -> {position bucket in the string: letters lost there}


def lost_extra(want, got, where=None):
    got = got or ""
    if got[:1].lower() == want[:1].lower(): got = want[:1] + got[1:]  # Docs capitalises a line's first letter: not a loss
    m = difflib.SequenceMatcher(None, want, got, autojunk=False)
    same = sum(b.size for b in m.get_matching_blocks())
    if where is not None:
        for op, i1, i2, _, _ in m.get_opcodes():
            if op in ("delete", "replace"):
                for i in range(i1, i2):
                    b = "first" if i == 0 else f"{i // 10 * 10}-{i // 10 * 10 + 9}"
                    POS.setdefault(where, {}).setdefault(b, 0); POS[where][b] += 1
    return len(want) - same, len(got) - same


def watch(s, log):
    """Record main-frame navigations and console errors, so a reload during typing has a cause on record."""
    s.pg.on("framenavigated", lambda fr: fr == s.pg.main_frame and log.append(f"navigated to {fr.url.split('/', 3)[-1]!r}"))
    s.pg.on("console", lambda m: m.type in ("error", "warning") and log.append(f"console {m.type}: {m.text[:160]}"))
    s.pg.on("pageerror", lambda e: log.append(f"pageerror: {str(e)[:160]}"))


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
                lo, ex = lost_extra(text, got, ("sheets", s.br, d))
                tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
                if not got: tot["commits_lost"] += 1
        except Exception as e:  # the page reloaded / lost its hook mid-run: that is a result, not a script error
            tot["crashed"] = str(e)[:60]
            try: tot["crashed"] += f" | url={s.pg.url.split('/', 3)[-1]!r} title={s.pg.title()!r}"
            except Exception: pass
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
            lo, ex = (0, 0) if got.lower() == text.lower() else lost_extra(text.lower(), got.lower(), ("docs", s.br, d))  # Docs capitalises letters itself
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
            s.click_text("workspace:search"); time.sleep(0.3)
            before = s.snapshot("home.search") or ""  # the box may keep earlier text: judge only what this run added
            typ(text, d); time.sleep(0.2)
            got = s.snapshot("home.search") or ""
            if got.startswith(before): got = got[len(before):]
            lo, ex = lost_extra(text, got, ("drive", s.br, d))
            tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
            key("ctrl+a"); key("BackSpace"); key("Escape")
        res[d] = tot
    return res


def textarea(s, delays, strings):
    """Control: a plain <textarea> in the same browser on the same box. Loss here = the box/xdotool, not our apps."""
    res = {}
    s.pg.set_content("<textarea id=t style='width:900px;height:600px' autocapitalize=off spellcheck=false></textarea>")
    s.pg.click("#t"); time.sleep(0.3)
    for d in delays:
        tot = {"lost": 0, "extra": 0, "commits_lost": 0, "n": 0}
        for text in strings:
            typ(text, d); key("Return"); time.sleep(0.1)
            lines = s.pg.eval_on_selector("#t", "e => e.value").split("\n")
            got = lines[-2] if len(lines) >= 2 else ""
            lo, ex = lost_extra(text, got, ("textarea", s.br, d))
            tot["lost"] += lo; tot["extra"] += ex; tot["n"] += 1
            if got == "": tot["commits_lost"] += 1
        res[d] = tot
    return res


APPS = {"sheets": sheets, "docs": docs, "drive": drive, "textarea": textarea}


SMOKE = []


def smoke_sheets(s):
    """Card 109 smoke after the typing run: a click moves the active cell, typing lands in it, the wheel scrolls."""
    def check(name, ok, info=""):
        SMOKE.append(ok)
        print(f"SMOKE {s.br}: {'pass' if ok else 'FAIL'}: {name} {'' if ok else info}")
    try:
        open_app(s, "sheets"); time.sleep(3)
        a0 = s.snapshot("active"); s.click_xy(400, 400); a1 = s.snapshot("active")
        check("a click moves the active cell", a1 and a1 != a0, (a0, a1))
        s.pg.keyboard.type("smoke132", delay=0); s.pg.keyboard.press("Enter"); time.sleep(1)
        s.hook("selection.set", range=a1); time.sleep(0.3)
        got = s.snapshot("cell.input")
        check("text typed at full speed lands in the cell", got == "smoke132", got)
        s.shot(f"sheets-{s.br}")
        before = s.pg.screenshot(); s.pg.mouse.move(600, 500); s.pg.mouse.wheel(0, 800); time.sleep(1)
        check("wheel scrolls the grid", s.pg.screenshot() != before)
        s.shot(f"sheets-scrolled-{s.br}")
    except Exception as e:
        check("smoke ran", False, str(e)[:120])


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--runs", type=int, default=30)
    p.add_argument("--delays", default="0,5,15,30")
    p.add_argument("--apps", default="textarea,sheets,docs,drive")
    p.add_argument("--browsers", default="chromium,firefox")
    p.add_argument("--remote", action="store_true")
    p.add_argument("--shots", help="local dir for the screenshots (pulled back from CT105)")
    a = p.parse_args()
    if not a.remote:
        argv = sys.argv[1:]
        shots = argv[argv.index("--shots") + 1] if "--shots" in argv else None
        sys.exit(ship_and_run(__file__, argv, "/tmp/fast-typing-input", shots_to=shots))
    delays = [int(x) for x in a.delays.split(",")]
    strings = make_strings(a.runs)
    rows = []
    for app in a.apps.split(","):
        for br in a.browsers.split(","):
            with Session(br, testn=a.testn, outdir="shots") as s:
                s.sign_in("ada"); log = []; watch(s, log)
                for d, t in APPS[app](s, delays, strings).items():
                    rows.append((app, br, d, t))
                for line in log[-15:]: print(f"LOG {app}/{br}: {line}")
                if app == "sheets":
                    smoke_sheets(s)
    print("| app | browser | ms/key | strings | letters lost | extra | commits lost |\n|---|---|---|---|---|---|---|")
    for app, br, d, t in rows:
        print(f"| {app} | {br} | {d} | {t['n']} | {t['lost']} | {t['extra']} | {t['commits_lost']} |")
    for r in rows:
        if r[3].get("crashed"): print(f"NOTE {r[0]}/{r[1]}/{r[2]}ms: page reloaded / hook lost after {r[3]['n']} strings ({r[3]['crashed']})")
    for (app, br, d), b in sorted(POS.items()): print(f"WHERE {app}/{br}/{d}ms lost by position: {dict(sorted(b.items()))}")
    bad = [r for r in rows if r[2] >= 5 and (r[3]["lost"] or r[3]["commits_lost"] or r[3].get("crashed"))]
    if SMOKE: print("SMOKE: " + ("pass" if all(SMOKE) else "FAIL"))
    print("LOSS AT >=5 ms: " + ("YES: " + ", ".join(f"{r[0]}/{r[1]}/{r[2]}ms" for r in bad) if bad else "none"))


main()
