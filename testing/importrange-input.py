#!/usr/bin/env python3
"""Real-input check of IMPORTRANGE (steps E1 + H0-H3) in desktop Chromium and Firefox.

The server reads the other file only after someone who may edit this file and may open the other one presses Allow in
the bar under the toolbar (H2/H3): ada's formula first shows #REF! and the bar; hovering the cell explains why; after
she clicks Allow (real click) it must show her source file's values (and behave like any formula for dependents, undo/redo, copy/paste, save/reload); a missing file,
a wrong range and the file's own link must show #REF!; bob, who cannot open ada's file, must get #REF! and none of her
data (bob's cells and every live-editing message his tab receives are searched for her values). Also: a second tab, a
range over the cell limit, and what the file shows after everyone left and it is opened again (printed, not judged).
bob's Allow for ada's file must be refused with the server's words. Not built yet: refresh when the source changes.

    importrange-input.py --testn 67 [--browsers chromium,firefox]
"""
import os, subprocess, sys, time
PROD = bool(os.environ.get("STARBASE_PROD"))  # PROD mode: see starbase-helper-rules.md

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
RANGE = "Sheet1!A1:B3"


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


def share(s, fid, who):
    if PROD: return  # only claude exists on production
    r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data={"people": {who: "edit"}})
    assert r.ok, f"sharing {fid} with {who}: {r.status} {r.text()[:200]}"


def open_file(s, fid):
    s.pg.goto(f"{s.base}/?file={fid}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == fid, 40); time.sleep(3)
    s.click_xy(700, 500)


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


def check(br, testn, base):
    res = {}

    def note(name, ok, detail=None):
        res[name] = bool(ok)
        if not ok: print(f"  [{br}] {name}: {detail}", flush=True)

    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada"); ada_log = []; tap(s.pg, ada_log)
        # A plain file shared with bob that holds no import: where bob tries his own formula.
        new_sheet(s); enter(s, "M9", "start"); assert saved(s), "shared file not saved"
        plain = s.wait_for(lambda: s.snapshot("fileId"), 30); share(s, plain, "bob")
        # Source file, owned by ada, with values no other file should show unless ada imports them.
        new_sheet(s)
        for a1, v in SRC.items(): enter(s, a1, v)
        # The limit counts the asked range cut down to the part of the sheet in use: put a far cell in use (26 x 2000 cells).
        s.hook("cell.set", cell="Z2000", input="far"); time.sleep(1)
        assert saved(s), "source not saved"
        src = s.wait_for(lambda: s.snapshot("fileId"), 30); assert src, "source has no file id"
        link = f"{s.base}/?file={src}"
        formula = f'=IMPORTRANGE("{link}","{RANGE}")'

        # Destination file, also ada's.
        new_sheet(s)
        # The very first edit of a new file cannot be undone (also true without IMPORTRANGE), so it is not the formula.
        enter(s, "M9", "start")
        enter(s, "A1", formula); time.sleep(3)
        note("0 before Allow: #REF!, the bar names the source", cell(s, "A1")[0] == "#REF!" and imports(s).get("need") == [link], imports(s))
        tip = hover_tip(s, "A1"); s.shot(f"{br}-needs-allow")
        note("0b hovering the #REF! cell says it needs Allow", "Allow" in tip, tip)
        seen = allow(s, f"{br}-loading")
        ok, got = arrives(s, BLOCK, VALS); s.shot(f"{br}-imported")
        print(f"  INFO [{br}] Loading state seen after Allow: {seen}", flush=True)
        note("0c the bar is gone once the values are in", imports(s).get("bar") == "none", imports(s))
        note("1 ada's formula shows her source file's values", ok and "IMPORTRANGE" in cell(s, "A1")[1].upper(), got)
        note("1b ada's tab received the values over live editing (proves the recorder sees them)", leaked(ada_log) == sorted(VALS), leaked(ada_log))
        dst = s.wait_for(lambda: s.snapshot("fileId"), 30)
        # A second tab on the same file sees the values without anyone typing there.
        first = s.pg; s.pg = s.ctx.new_page()
        try:
            s.pg.goto(f"{s.base}/?file={dst}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == dst, 40); time.sleep(3)
            ok, got = arrives(s, BLOCK, VALS); s.shot(f"{br}-second-tab")
            note("1c a second tab on the same file shows the values", ok, got)
        finally:
            s.pg.close(); s.pg = first; s.pg.bring_to_front(); time.sleep(1); s.click_xy(700, 500)
        enter(s, "D1", "=A1+1")
        note("2 a formula using the import calculates", cell(s, "D1")[0] == "741164", cell(s, "D1"))

        s.hook("selection.set", range="F1"); s.key("ctrl+z"); s.key("ctrl+z"); time.sleep(1)
        u = cell(s, "A1"), cell(s, "B2"), cell(s, "D1")
        s.key("ctrl+y"); s.key("ctrl+y")
        ok, got = arrives(s, BLOCK + ("D1",), VALS + ["741164"])
        note("3 undo removes the import, redo brings the values back", u == (("", ""), ("", ""), ("", "")) and ok, f"undo={u} redo={got}")

        s.hook("selection.set", range="A1"); s.key("ctrl+c"); s.hook("selection.set", range="A6"); s.key("ctrl+v")
        ok, got = arrives(s, ("A6", "B6", "A7", "B7", "A8", "B8"), VALS)
        note("4 copy and paste of the formula", ok and "IMPORTRANGE" in cell(s, "A6")[1].upper(), got)

        # Every way it must fail, each #REF! with no data: no such file, no such sheet, a link to somewhere else, itself.
        bad = {
            "a range over the 50,000-cell limit": f'=IMPORTRANGE("{link}","Sheet1!A1:Z2000")',
            "no such file": '=IMPORTRANGE("nosuchfile00","A1:B2")',
            "no such sheet": f'=IMPORTRANGE("{link}","Nope!A1:B2")',
            "a Google link": '=IMPORTRANGE("https://docs.google.com/spreadsheets/d/abc","A1:B2")',
            "its own file": f'=IMPORTRANGE("{dst}","A1:B2")',
        }
        for n, (why, f) in enumerate(bad.items()):
            a1 = f"P{1 + 4 * n}"; before = len(ada_log)
            enter(s, a1, f); time.sleep(3)
            got = cells(s, (a1, f"Q{1 + 4 * n}", f"P{2 + 4 * n}"))
            note(f"7 {why} shows #REF!", got == ["#REF!", "", ""], got)
            print(f"  INFO [{br}] {why}: server said {kinds(ada_log[before:])}", flush=True)
        s.shot(f"{br}-errors")

        # 6: other functions (typed), including a spilled array.
        enter(s, "F1", "=SUM(1,2,3)"); enter(s, "F2", "=SEQUENCE(3)")
        for a1, t in {"H1": "name", "I1": "n", "H2": "ann", "I2": "5", "H3": "bo", "I3": "9"}.items(): s.hook("cell.set", cell=a1, input=t)
        enter(s, "K1", '=QUERY(H1:I3,"select H where I > 6")')
        got = cells(s, ("F1", "F2", "F4", "K1", "K2"))
        note("6 SUM, spill, QUERY still work", got == ["6", "1", "3", "name", "bo"], got)

        # 5: save, reload: the formula and the imported values are still there (kept in the file, not fetched again).
        s.hook("selection.set", range="M1"); assert saved(s), "destination not saved"
        open_file(s, dst)
        ok, got = arrives(s, BLOCK + ("D1",), VALS + ["741164"]); s.shot(f"{br}-reloaded")
        note("5 save and reload keep the formula and the values", ok and cell(s, "A1")[1] == formula, f"{got} {cell(s, 'A1')}")

        # The source must be untouched by all of this.
        s.pg.goto(f"{s.base}/?file={src}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId") == src, 40); time.sleep(3)
        got = cells(s, list(SRC))
        note("source file unchanged", got == VALS, got)
        share(s, dst, "bob")

    # bob may edit the plain file but cannot open ada's source: his formula must show an error, never her values.
    # PROD mode: production has only the claude account, so the bob checks are test-server only (reported, not failed).
    if PROD: print(f"  INFO [{br}] PROD: bob checks skipped (need a second user); the single-user checks above stand", flush=True)
    with Session(br, testn=testn, base=base, outdir="shots") as s:
      if not PROD:
        s.sign_in("bob"); bob_log = []; tap(s.pg, bob_log)
        open_file(s, plain)
        enter(s, "A1", f'=IMPORTRANGE("{s.base}/?file={src}","{RANGE}")'); time.sleep(6)
        vals = cells(s, BLOCK); s.shot(f"{br}-bob")
        note("bob gets an error, not ada's data", vals[0] == "#REF!" and not any(v in VALS for v in vals), vals)
        allow(s); time.sleep(3); s.shot(f"{br}-bob-refused")
        note("bob's Allow is refused with the server's words", "can't open" in (imports(s).get("refused") or ""), imports(s))
        vals = cells(s, BLOCK)
        note("still no data for bob after his Allow", not any(v in VALS for v in vals), vals)
        # Typed again (a second try), and as a bare id: still nothing.
        enter(s, "E1", f'=IMPORTRANGE("{src}","A1:B3")'); time.sleep(6)
        vals = cells(s, ("E1", "F1", "E2", "F2", "A1", "B2"))
        note("bob's second try with the bare id gets nothing either", vals[0] == "#REF!" and not any(v in VALS for v in vals), vals)
        # The same answer as for a file that does not exist.
        before = len(bob_log); enter(s, "E6", '=IMPORTRANGE("nosuchfile00","A1:B3")'); time.sleep(4)
        note("bob: a missing file shows the same as no access", cell(s, "E6")[0] == cell(s, "A1")[0] == "#REF!", (cell(s, "E6"), cell(s, "A1")))
        print(f"  INFO [{br}] bob: server said {kinds(bob_log)}", flush=True)
        note(f"none of the {len(bob_log)} live-editing messages bob's tab received carries ada's data", len(bob_log) > 3 and not leaked(bob_log), leaked(bob_log))
        # ada's file that already holds her working import, shared with bob: he sees what she imported (plan answer 2),
        # and his own formula there still gets nothing.
        open_file(s, dst)
        ok, got = arrives(s, BLOCK, VALS)
        print(f"  INFO [{br}] bob, in ada's shared file with her working import, sees: {got}", flush=True)
        # H2: the allow belongs to the pair (this file, ada's source) and reads with ada's rights, as in Google Sheets
        # (any editor of a file whose import was allowed can import from that source). So bob's formula here works.
        enter(s, "A20", f'=IMPORTRANGE("{src}","A1:B3")'); time.sleep(6)
        vals = cells(s, ("A20", "B20", "A21", "B21")); s.shot(f"{br}-bob-in-shared")
        note("bob's formula in ada's file whose import she allowed reads like hers (Google's per-pair allow)", vals == VALS[:4], vals)
    # E2: everyone has left; the room closes 10 s later and saves. Opened again, the imports come
    # back from the file (StarSheets' section), dependents included, with nothing fetched.
    time.sleep(25)
    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada"); open_file(s, dst)
        ok, got = arrives(s, BLOCK + ("D1",), VALS + ["741164"], secs=30); s.shot(f"{br}-reopened")
        note("after close and reopen ada's import and its dependent still show the values", ok, got)
    # Close again, then bob (who can't open the source) opens the file first: he sees what the file saved.
    if not PROD:
        time.sleep(25)
        with Session(br, testn=testn, base=base, outdir="shots") as s:
            s.sign_in("bob"); open_file(s, dst)
            ok, got = arrives(s, BLOCK, VALS, secs=30); s.shot(f"{br}-bob-reopened")
            note("bob opening the closed file first sees the saved import values", ok, got)
    assert len(res) >= (6 if PROD else 12), f"only {len(res)} checks ran"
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
