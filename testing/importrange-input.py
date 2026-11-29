#!/usr/bin/env python3
"""Real-input check of IMPORTRANGE (steps E1 + H0/H1) in desktop Chromium and Firefox.

The server reads the other file for the person who typed the formula, if that person may open it: ada's formula must show
her source file's values (and behave like any formula for dependents, undo/redo, copy/paste, save/reload); a missing file,
a wrong range and the file's own link must show #REF!; bob, who cannot open ada's file, must get #REF! and none of her
data. Not built yet, so not checked here: the "Allow access" bar, refresh when the source changes, hover texts.

    importrange-input.py --testn 67 [--browsers chromium,firefox]
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
RANGE = "Sheet1!A1:B2"


def typ(t):
    subprocess.run(["xdotool", "type", "--delay", "100", t], check=True)


def cell(s, a1):
    s.hook("selection.set", range=a1); time.sleep(0.4)
    c = s.snapshot("cell") or {}
    return str(c.get("value") or ""), str(c.get("input") or "")


def enter(s, a1, text):
    """Select the cell, then type with the real keyboard and press Return."""
    s.hook("selection.set", range=a1); time.sleep(0.3)
    typ(text); s.key("Return"); time.sleep(0.8)
    got = cell(s, a1)[1]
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


SRC = {"A1": "7411", "B1": "7422", "A2": "7433", "B2": "7444"}
VALS = list(SRC.values())


def check(br, testn, base):
    res = {}

    def note(name, ok, detail=None):
        res[name] = bool(ok)
        if not ok: print(f"  [{br}] {name}: {detail}", flush=True)

    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada")
        # Source file, owned by ada, with values no other file should show unless ada imports them.
        new_sheet(s)
        for a1, v in SRC.items(): enter(s, a1, v)
        assert saved(s), "source not saved"
        src = s.wait_for(lambda: s.snapshot("fileId"), 30); assert src, "source has no file id"
        link = f"{s.base}/?file={src}"
        formula = f'=IMPORTRANGE("{link}","{RANGE}")'

        # Destination file, also ada's.
        new_sheet(s)
        # The very first edit of a new file cannot be undone (also true without IMPORTRANGE), so it is not the formula.
        enter(s, "M9", "start")
        enter(s, "A1", formula)
        ok, got = arrives(s, ("A1", "B1", "A2", "B2"), VALS); s.shot(f"{br}-imported")
        note("1 ada's formula shows her source file's values", ok and "IMPORTRANGE" in cell(s, "A1")[1].upper(), got)
        enter(s, "D1", "=A1+1")
        note("2 a formula using the import calculates", cell(s, "D1")[0] == "7412", cell(s, "D1"))

        s.hook("selection.set", range="F1"); s.key("ctrl+z"); s.key("ctrl+z"); time.sleep(1)
        u = cell(s, "A1"), cell(s, "B2"), cell(s, "D1")
        s.key("ctrl+y"); s.key("ctrl+y")
        ok, got = arrives(s, ("A1", "B1", "A2", "B2", "D1"), VALS + ["7412"])
        note("3 undo removes the import, redo brings the values back", u == (("", ""), ("", ""), ("", "")) and ok, f"undo={u} redo={got}")

        s.hook("selection.set", range="A1"); s.key("ctrl+c"); s.hook("selection.set", range="A6"); s.key("ctrl+v")
        ok, got = arrives(s, ("A6", "B6", "A7", "B7"), VALS)
        note("4 copy and paste of the formula", ok and "IMPORTRANGE" in cell(s, "A6")[1].upper(), got)

        # Every way it must fail, each #REF! with no data: no such file, no such sheet, a link to somewhere else, itself.
        dst = s.wait_for(lambda: s.snapshot("fileId"), 30)
        bad = {
            "no such file": '=IMPORTRANGE("nosuchfile00","A1:B2")',
            "no such sheet": f'=IMPORTRANGE("{link}","Nope!A1:B2")',
            "a Google link": '=IMPORTRANGE("https://docs.google.com/spreadsheets/d/abc","A1:B2")',
            "its own file": f'=IMPORTRANGE("{dst}","A1:B2")',
        }
        for n, (why, f) in enumerate(bad.items()):
            a1 = f"P{1 + 4 * n}"
            enter(s, a1, f); time.sleep(3)
            got = cells(s, (a1, f"Q{1 + 4 * n}", f"P{2 + 4 * n}"))
            note(f"7 {why} shows #REF!", got == ["#REF!", "", ""], got)

        # 6: other functions (typed), including a spilled array.
        enter(s, "F1", "=SUM(1,2,3)"); enter(s, "F2", "=SEQUENCE(3)")
        for a1, t in {"H1": "name", "I1": "n", "H2": "ann", "I2": "5", "H3": "bo", "I3": "9"}.items(): s.hook("cell.set", cell=a1, input=t)
        enter(s, "K1", '=QUERY(H1:I3,"select H where I > 6")')
        got = cells(s, ("F1", "F2", "F4", "K1", "K2"))
        note("6 SUM, spill, QUERY still work", got == ["6", "1", "3", "name", "bo"], got)

        # 5: save, reload: the formula and the imported values are still there (kept in the file, not fetched again).
        s.hook("selection.set", range="M1"); assert saved(s), "destination not saved"
        s.pg.goto(f"{s.base}/?file={dst}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == dst, 40); time.sleep(3)
        s.click_xy(700, 500)
        ok, got = arrives(s, ("A1", "B1", "A2", "B2", "D1"), VALS + ["7412"]); s.shot(f"{br}-reloaded")
        note("5 save and reload keep the formula and the values", ok and cell(s, "A1")[1] == formula, f"{got} {cell(s, 'A1')}")

        # The source must be untouched by all of this.
        s.pg.goto(f"{s.base}/?file={src}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == src, 40); time.sleep(3)
        got = cells(s, list(SRC))
        note("source file unchanged", got == VALS, got)

    # bob cannot open ada's file: his formula must show an error, never ada's values, however long he waits.
    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("bob")
        new_sheet(s)
        enter(s, "M9", "start")
        enter(s, "A1", f'=IMPORTRANGE("{s.base}/?file={src}","{RANGE}")'); time.sleep(6)
        vals = cells(s, ("A1", "B1", "A2", "B2")); s.shot(f"{br}-bob")
        note("bob gets an error, not ada's data", vals[0] == "#REF!" and not any("74" in v for v in vals), vals)
        # Typed again (a second try), and as a bare id: still nothing.
        enter(s, "E1", f'=IMPORTRANGE("{src}","A1:B2")'); time.sleep(6)
        vals = cells(s, ("E1", "F1", "E2", "F2", "A1", "B2"))
        note("bob's second try with the bare id gets nothing either", vals[0] == "#REF!" and not any("74" in v for v in vals), vals)
    assert len(res) >= 12, f"only {len(res)} checks ran"
    for k, ok in res.items(): print(f"{'PASS' if ok else 'FAIL'} [{br}] {k}", flush=True)
    return sum(not ok for ok in res.values())


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d  # noqa: E731
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/importrange"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/importrange-input", pyname="importrange_input.py", shots_to=out))
    fails = 0
    for br in BROWSERS:
        try:
            fails += check(br, int(arg("--testn", 0)) or None, arg("--base"))
        except Exception as e:  # one browser failing must not hide the other
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    sys.exit(1 if fails else 0)
