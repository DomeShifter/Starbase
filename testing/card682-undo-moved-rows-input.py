#!/usr/bin/env python3
"""Card 682, step 3: Undo while somebody else moves rows in the same spreadsheet.
Ada and bob have it open. Bob ticks B5 with an x, right under ada's x in B4.
1 above: ada puts a row in at the top, so ada's x stands in B5 now and bob's in B6. Bob's Undo must leave ada's x and say why; Undo of
  what bob types next works as ever. 2 below: a row put in under bob's cell stops nothing. 3 sheet: neither does a new sheet of ada's.
4 again: a refused Undo pressed again skips that step, and the one before gets its turn. 5 back: bob's Undo is refused, ada takes her row
  back, and bob's Undo works. 6 merge: cells that ada merges elsewhere stop nothing.
All by real keys; ada's row and sheet by the command their menus use. Checked in both pages and after a reload.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card682-undo-moved-rows-input.py
Exit 1 on any FAIL, 3 when the test itself is broken."""
import json, os, secrets, sys, time
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_browser import session, _store_js, _login, J  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
MOVED = "Can't undo: rows, columns or cells have moved since, so this could change the wrong ones. Undo again to skip this change."
FAILS = []


def invalid(why): print("INVALID: " + str(why), flush=True); sys.exit(3)


def check(name, ok, seen=""):
    print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | {seen}", flush=True)
    if not ok: FAILS.append(name)


def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        v = fn()
        if v: return v
        time.sleep(0.2)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, cmd, **kw):
    r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(cmd)},{json.dumps(kw)}))"))
    if "ok" not in r: invalid(f"{cmd}: {r}")


def said(p): return (state(p).get("arrived") or {}).get("text") or ""


def go(p, cell):
    """To a cell near the corner, by keys."""
    p.bring_to_front(); p.keyboard.press("Escape"); p.keyboard.press("Control+Home")
    for _ in range(ord(cell[0]) - 65): p.keyboard.press("ArrowRight")
    for _ in range(int(cell[1:]) - 1): p.keyboard.press("ArrowDown")
    if not wait(lambda: state(p).get("active") == cell, 5): invalid(f"not in {cell}: {state(p).get('active')}")


def typed(p, cell, words):
    go(p, cell); p.keyboard.type(words); p.keyboard.press("Enter"); time.sleep(0.6)  # sent before the page goes to the back


def cells(p):
    """What A1:D9 holds."""
    go(p, "A1"); p.keyboard.down("Shift")
    for _ in range(3): p.keyboard.press("ArrowRight")
    for _ in range(8): p.keyboard.press("ArrowDown")
    p.keyboard.up("Shift"); time.sleep(0.4)
    return {c[0]: c[1] for c in state(p).get("cells") or []}


def main():
    with session(headless=B == "chromium", browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1280, "height": 800})
            c.add_init_script(_store_js(False)); _login(c, s.base, user, pw); return c

        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        api = ca.request

        def openp(c, fid):
            p = c.new_page(); s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and state(p).get("live"), 90): invalid("no live connection")
            p.mouse.click(600, 400); return p

        def scene(tag):
            r = api.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c682u' + tag))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            fid = r.json()["id"]
            r = api.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")
            pa, pb = openp(ca, fid), openp(cb, fid)
            typed(pa, "A4", "ada"); typed(pa, "B4", "x")
            typed(pb, "D1", "early"); typed(pb, "A5", "bob"); typed(pb, "B5", "x")
            want = {"A4": "ada", "B4": "x", "D1": "early", "A5": "bob", "B5": "x"}
            if cells(pa) != want or cells(pb) != want: invalid(f"the start is not right: {cells(pa)} {cells(pb)}")
            return fid, pa, pb

        def undo(p): p.bring_to_front(); p.keyboard.press("Escape"); p.keyboard.press("Control+z"); time.sleep(1.5)

        def both(tag, what, pa, pb, want):
            a, b = cells(pa), cells(pb)
            check(f"{tag}: {what}", a == want and b == want, a if a == b else [a, b])

        # 1 above
        fid, pa, pb = scene("above")
        run(pa, "home.insertRows", rows="1:1"); time.sleep(1)
        moved = {"A5": "ada", "B5": "x", "D2": "early", "A6": "bob", "B6": "x"}
        both("above", "ada's row came in at both", pa, pb, moved)
        undo(pb)
        pb.screenshot(path=os.path.join(s.shots, f"{B}-above-bob.png"))
        check("above: bob reads why, word for word", said(pb) == MOVED, said(pb))
        check("above: ada reads nothing of it", said(pa) == "", said(pa))
        both("above", "ada's x is still there, and bob's", pa, pb, moved)
        typed(pb, "D4", "late"); undo(pb)
        both("above", "what bob types now is undone as ever", pa, pb, moved)
        fresh = openp(cb, fid); both("above", "the same after opening it again", pa, fresh, moved)
        for p in (pa, pb, fresh): p.close()

        # 2 below
        fid, pa, pb = scene("below")
        run(pa, "home.insertRows", rows="7:7"); time.sleep(1); undo(pb)
        both("below", "bob's x is undone, ada's stays", pa, pb, {"A4": "ada", "B4": "x", "D1": "early", "A5": "bob"})
        check("below: no message", said(pb) == "", said(pb))
        for p in (pa, pb): p.close()

        # 3 a new sheet
        fid, pa, pb = scene("sheet")
        run(pa, "home.insertSheet"); time.sleep(1); undo(pb); undo(pb)
        got = cells(pb)
        check("sheet: both steps of bob's are undone", got == {"A4": "ada", "B4": "x", "D1": "early"}, got)
        check("sheet: no message", said(pb) == "", said(pb))
        for p in (pa, pb): p.close()

        # 4 pressed again
        fid, pa, pb = scene("again")
        run(pa, "home.insertRows", rows="4:4"); time.sleep(1); undo(pb); undo(pb)
        moved = {"D1": "early", "A5": "ada", "B5": "x", "A6": "bob", "B6": "x"}
        both("again", "refused twice, nothing changed", pa, pb, moved)
        check("again: bob reads why", said(pb) == MOVED, said(pb))
        undo(pb); del moved["D1"]
        both("again", "the third is for what he typed first", pa, pb, moved)
        for p in (pa, pb): p.close()

        # 5 the row is taken back
        fid, pa, pb = scene("back")
        run(pa, "home.insertRows", rows="1:1"); time.sleep(1); undo(pb)
        check("back: bob is refused", said(pb) == MOVED, said(pb))
        undo(pa); undo(pb)
        both("back", "ada's row is gone and bob's x is undone", pa, pb, {"A4": "ada", "B4": "x", "D1": "early", "A5": "bob"})
        for p in (pa, pb): p.close()

        # 6 a merge elsewhere
        fid, pa, pb = scene("merge")
        run(pa, "home.mergeCells", range="C8:D8"); time.sleep(1); undo(pb)
        both("merge", "bob's x is undone, ada's stays", pa, pb, {"A4": "ada", "B4": "x", "D1": "early", "A5": "bob"})
        check("merge: no message", said(pb) == "", said(pb))
    print(f"{'FAILED ' + str(len(FAILS)) if FAILS else 'ALL PASS'} {B}", flush=True)
    sys.exit(1 if FAILS else 0)


main()
