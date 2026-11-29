#!/usr/bin/env python3
"""Real-input check of IMPORTRANGE with a named range (card #72) in desktop Chromium and Firefox.

ada has a source file with the cells A1:B3 and a named range "cityPop" over them (defined through the test hook: the
Name Manager is not what is under test). In a second file she types, with the real keyboard,
=IMPORTRANGE("<link>","cityPop") and presses Allow with the real mouse: the six values must arrive. Then a name the
source does not have must give #REF! and its hover text must say what is wrong (a named range such as "cityPop").

    importrange-named-input.py --testn 50 [--browsers chromium,firefox]
"""
import os, subprocess, sys, time
PROD = bool(os.environ.get("STARBASE_PROD"))  # PROD mode: see starbase-helper-rules.md

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(t):
    # The first key opens the cell editor: give it time before the rest (keys were lost on a busy test box).
    subprocess.run(["xdotool", "type", "--delay", "150", t[:1]], check=True); time.sleep(0.7)
    if t[1:]: subprocess.run(["xdotool", "type", "--delay", "150", t[1:]], check=True)
    time.sleep(0.3)


def cell(s, a1):
    s.hook("selection.set", range=a1); time.sleep(0.4)
    c = s.snapshot("cell") or {}
    return str(c.get("value") or ""), str(c.get("input") or "")


def enter(s, a1, text):
    """Select the cell, then type with the real keyboard and press Return."""
    for _ in range(4):  # xdotool sometimes loses a key under load: type again, never set the cell another way
        s.hook("selection.set", range=a1); time.sleep(0.3)
        typ(text); s.key("Return"); time.sleep(0.8)
        got = cell(s, a1)[1]
        if got == text: break
        s.hook("selection.set", range=a1); s.key("Delete")
    if got != text: s.shot(f"{s.br}-typing-failed"); print("  INFO state:", {k: v for k, v in s.snapshot().items() if k in ("saveIcon", "selection", "cell", "editing", "message", "dialog", "fileId")}, "keys:", sorted(s.snapshot())[:40], flush=True)
    assert got == text, f"typed {text!r} into {a1}, the cell holds {got!r}"


def saved(s, secs=60):
    return bool(s.wait_for(lambda: s.snapshot("saveIcon") == "saved", secs, 0.3))


def new_sheet(s):
    s.open("sheets"); time.sleep(3); s.click_xy(700, 500); time.sleep(0.5)


def cells(s, names):
    return [cell(s, a)[0] for a in names]


def arrives(s, names, want, secs=20):
    """Waits until the cells show `want` (the server reads the other file a moment after the formula is typed)."""
    got = None
    end = time.time() + secs
    while time.time() < end:
        got = cells(s, names)
        if got == want: return True, got
        time.sleep(0.5)
    return False, got


SRC = {"A1": "741163", "B1": "742265", "A2": "743367", "B2": "744469", "A3": "745571", "B3": "746673"}
VALS = list(SRC.values())
BLOCK = ("A1", "B1", "A2", "B2", "A3", "B3")


def tap(pg, log):
    """Records every live-editing (WebSocket) message this tab receives, as text."""
    pg.on("websocket", lambda ws: ws.on("framereceived", lambda p: log.append(p if isinstance(p, str) else bytes(p).decode("latin1"))))


def kinds(log):
    """The error words the server sent, each with a little of what surrounds it."""
    import re
    return [m.group(0) for f in log for m in re.finditer(r'.{0,90}(notFound|tooLarge|badRange|circular).{0,40}', f)][:4]


def leaked(log):
    return sorted({v for v in VALS for f in log if v in f})

SRC = {"A1": "741163", "B1": "742265", "A2": "743367", "B2": "744469", "A3": "745571", "B3": "746673"}
VALS = list(SRC.values())
BLOCK = ("A1", "B1", "A2", "B2", "A3", "B3")


def imports(s):
    return s.snapshot("imports") or {}


def hover_tip(s, a1):
    """Real mouse over a cell (via the hook's cell position), returns the error tip's text."""
    s.hook("selection.set", range=a1); time.sleep(0.4)
    xy = s.snapshot("activeXY")
    if xy: s.pg.mouse.move(xy[0] + 5, xy[1] + 2); time.sleep(1.2)
    return s.snapshot("errorTip") or ""


def allow(s, shot=None):
    """Waits for the Allow bar, clicks Allow with the real mouse, returns whether Loading was seen (shot of it if named)."""
    assert s.wait_for(lambda: imports(s).get("bar") == "allow", 20), f"no Allow bar: {imports(s)}"
    s.click_text("imports:allow")
    seen = bool(s.wait_for(lambda: imports(s).get("loading") or imports(s).get("bar") == "loading", 5, 0.1))
    if seen and shot: s.shot(shot)
    return seen

def allow(s):
    assert s.wait_for(lambda: imports(s).get("bar") == "allow", 20), f"no Allow bar: {imports(s)}"
    s.click_text("imports:allow")


def check(br, testn, base):
    res = {}

    def note(name, ok, detail=None):
        res[name] = bool(ok)
        if not ok: print(f"  [{br}] {name}: {detail}", flush=True)

    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada")
        new_sheet(s)
        for a1, v in SRC.items(): enter(s, a1, v)
        s.hook("formulas.defineName", name="cityPop", refersTo="=Sheet1!$A$1:$B$3"); time.sleep(1)
        assert saved(s), "source not saved"
        src = s.wait_for(lambda: s.snapshot("fileId"), 30); assert src, "source has no file id"
        link = f"{s.base}/?file={src}"
        new_sheet(s)
        enter(s, "M9", "start")
        enter(s, "A1", f'=IMPORTRANGE("{link}","cityPop")'); time.sleep(3)
        allow(s)
        ok, got = arrives(s, BLOCK, VALS); s.shot(f"{br}-named-imported")
        note("1 a named range of the source shows its cells", ok, got)
        enter(s, "A6", f'=IMPORTRANGE("{link}","noSuchName")'); time.sleep(3)
        note("2 a name the source does not have shows #REF!", cell(s, "A6")[0] == "#REF!", cell(s, "A6"))
        tip = hover_tip(s, "A6"); s.shot(f"{br}-bad-name")
        note("3 the hover says what is wrong and names a named range", "named range" in tip and "cityPop" in tip, tip)
        enter(s, "A9", '=IMPORTRANGE("https://example.org/","cityPop")'); time.sleep(3)
        tip = hover_tip(s, "A9")
        note("4 a link that is not a file link says to use the file link or code", "link" in tip and "code" in tip, tip)
    for k, ok in res.items(): print(f"{'PASS' if ok else 'FAIL'} [{br}] {k}", flush=True)
    return sum(not ok for ok in res.values())


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/importrange-named"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/importrange-named-input", pyname="importrange_named_input.py", shots_to=out))
    fails = 0
    for br in BROWSERS:
        try:
            fails += check(br, int(arg("--testn", 0)) or None, arg("--base"))
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    sys.exit(1 if fails else 0)
