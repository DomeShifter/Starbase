#!/usr/bin/env python3
"""Real-input check of IMPORTRANGE step E1 (engine only) in desktop Chromium and Firefox.

Step E1 fetches nothing: a typed IMPORTRANGE must show #REF! (never the other file's data), must not hang the app,
and must behave like any other formula for dependents, undo/redo, copy/paste and save/reload. The last part plays the
host's role through the test hook (`imports.set`) to prove that a delivered snapshot spills and can be cleared again.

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


def check(br, testn, base):
    res = {}
    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada")
        # Source file, owned by ada, with values no other file should show.
        new_sheet(s)
        for a1, v in {"A1": "7411", "B1": "7422", "A2": "7433", "B2": "7444"}.items(): enter(s, a1, v)
        assert saved(s), "source not saved"
        src = s.wait_for(lambda: s.snapshot("fileId"), 30); assert src, "source has no file id"
        link = f"{s.base}/?file={src}"
        formula = f'=IMPORTRANGE("{link}","{RANGE}")'

        # Destination file, also ada's.
        new_sheet(s)
        # The very first edit of a new file cannot be undone (also true without IMPORTRANGE), so it is not the formula.
        enter(s, "M9", "start")
        enter(s, "A1", formula)
        v, i = cell(s, "A1"); s.shot(f"{br}-typed")
        res["1 typed formula shows #REF!, no data"] = v == "#REF!" and "IMPORTRANGE" in i.upper() and "74" not in v
        enter(s, "D1", "=A1+1")
        res["2 dependent shows the error"] = cell(s, "D1")[0] == "#REF!"

        s.hook("selection.set", range="F1"); s.key("ctrl+z"); s.key("ctrl+z")
        u = cell(s, "A1"), cell(s, "D1")
        s.key("ctrl+y"); s.key("ctrl+y")
        r = cell(s, "A1"), cell(s, "D1")
        res["3 undo and redo"] = u == (("", ""), ("", "")) and r[0][0] == "#REF!" and "IMPORTRANGE" in r[0][1].upper() and r[1] == ("#REF!", "=A1+1")
        if not res["3 undo and redo"]: print(f"  [{br}] undo={u} redo={r}", flush=True)

        s.hook("selection.set", range="A1"); s.key("ctrl+c"); s.hook("selection.set", range="A6"); s.key("ctrl+v"); time.sleep(1.5)
        v, i = cell(s, "A6")
        res["4 copy and paste"] = v == "#REF!" and "IMPORTRANGE" in i.upper()
        if not res["4 copy and paste"]: print(f"  [{br}] pasted={v!r} {i!r}", flush=True)

        # 6: other functions (typed), including a spilled array.
        enter(s, "F1", "=SUM(1,2,3)"); enter(s, "F2", "=SEQUENCE(3)")
        for a1, t in {"H1": "name", "I1": "n", "H2": "ann", "I2": "5", "H3": "bo", "I3": "9"}.items(): s.hook("cell.set", cell=a1, input=t)
        enter(s, "K1", '=QUERY(H1:I3,"select H where I > 6")')
        got = [cell(s, a)[0] for a in ("F1", "F2", "F4", "K1", "K2")]
        res["6 SUM, spill, QUERY still work"] = got == ["6", "1", "3", "name", "bo"]
        if not res["6 SUM, spill, QUERY still work"]: print(f"  [{br}] others={got}", flush=True)

        # 5: save, reload, formula text still there.
        s.hook("selection.set", range="M1"); assert saved(s), "destination not saved"
        dst = s.wait_for(lambda: s.snapshot("fileId"), 30)
        s.pg.goto(f"{s.base}/?file={dst}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == dst, 40); time.sleep(3)
        s.click_xy(700, 500)
        v, i = cell(s, "A1"); s.shot(f"{br}-reloaded")
        res["5 save and reload keep the formula"] = v == "#REF!" and i == formula
        if not res["5 save and reload keep the formula"]: print(f"  [{br}] reloaded={v!r} {i!r}", flush=True)

        # Engine path in the browser: the host's part played through the hook. Snapshot spills, clear gives #REF! back.
        enter(s, "A10", formula)
        s.hook("imports.set", source=link, range=RANGE, values=[[1, 2], [3, 4]]); time.sleep(1)
        sp = [cell(s, a)[0] for a in ("A10", "B10", "A11", "B11")]; s.shot(f"{br}-snapshot")
        s.hook("imports.set", source=link, range=RANGE, clear=True); time.sleep(1)
        res["delivered snapshot spills, clear returns #REF!"] = sp == ["1", "2", "3", "4"] and cell(s, "A10")[0] == "#REF!"
        if not res["delivered snapshot spills, clear returns #REF!"]: print(f"  [{br}] spill={sp}", flush=True)

        # The source must be untouched by all of this.
        s.pg.goto(f"{s.base}/?file={src}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == src, 40); time.sleep(3)
        res["source file unchanged"] = [cell(s, a)[0] for a in ("A1", "B1", "A2", "B2")] == ["7411", "7422", "7433", "7444"]

    # bob cannot read ada's file: his formula must show an error, never ada's values.
    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("bob")
        new_sheet(s)
        enter(s, "A1", f'=IMPORTRANGE("{s.base}/?file={src}","{RANGE}")')
        vals = [cell(s, a)[0] for a in ("A1", "B1", "A2", "B2")]; s.shot(f"{br}-bob")
        res["bob gets an error, not ada's data"] = vals[0] == "#REF!" and not any("74" in v for v in vals)
        if not res["bob gets an error, not ada's data"]: print(f"  [{br}] bob={vals}", flush=True)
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
