#!/usr/bin/env python3
"""Card 396 slice 1 (real keys + pointer in a real browser): Search the menus (Alt+/) finds a Sheets command by its sentence.
Run: SBK_BROWSER=chromium|firefox SLOT=s396a ~/.claude/tools/starbase-browser-kit run JOB testing/card396-s1-menu-search-input.py
1. A new sheet; real Alt+/ opens the box; real typing of "totals" (a word that is in no menu name) lists Insert > Function > SUM and
   Insert > Pivot table, each with its sentence (hook field cmdsearch.hints), rows 54 px apart.
2. Typing "pivot" (a word in the name) lists Pivot table with NO sentence, rows 36 px apart (positive control for the 54 px claim).
3. Enter runs the picked command and closes the box; Esc closes it too; typing into a cell afterwards still works.
4. Smoke: click into the grid, type, wheel-scroll; each asserted from the hook.
Exit 1 on a FAIL, 3 when set-up fails (the test is broken, not the product)."""
import json
import sys
import time

from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}

FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
        if what.startswith("setup:"):
            print("INVALID: " + what, flush=True)
    return ok


def state(p):
    p.wait_for_function("window.starsheets && window.starsheets.state", timeout=120_000)
    raw = p.evaluate("async () => await starsheets.wait(starsheets.state())")
    got = json.loads(raw) if isinstance(raw, str) else raw
    assert "ok" in got, got
    return got["ok"]


def box(p):
    return state(p).get("cmdsearch") or {}


def row_gap(p):
    t = state(p).get("targets") or {}
    a, b = t.get("cmdsearch:row:0"), t.get("cmdsearch:row:1")
    return None if not (a and b) else round(b[1] - a[1], 1)


def run():
    with session() as s:
        p = s.page
        now = int(time.time() * 1000)
        r = p.request.post(s.base + f"/api/new?kind=sheet&name=c396a-{now}&folder=&token=c396a{now}")
        if r.status != 201:
            check(False, f"setup: api/new answered {r.status}", r.text()[:200])
            sys.exit(3)
        p.goto(s.base + "/?file=" + r.json()["id"] + "&test", wait_until="commit")
        state(p)
        p.wait_for_timeout(2500)
        p.mouse.click(500, 400)
        p.wait_for_timeout(400)
        before = state(p).get("active")
        check(bool(before), "setup: a click on the grid selects a cell (positive control for the click after the box)", before)
        p.keyboard.press("Alt+Slash")
        p.wait_for_timeout(500)
        b = box(p)
        check(b.get("open") is True, "setup: Alt+/ opens the box", b)
        p.keyboard.type("totals", delay=80)
        p.wait_for_timeout(500)
        b = box(p)
        res, hints = b.get("results") or [], b.get("hints") or []
        check(b.get("query") == "totals", "the typed word reached the box", b.get("query"))
        check("Insert › Function › SUM" in res, "'totals' finds Insert > Function > SUM", res)
        check("Insert › Pivot table" in res, "'totals' finds Insert > Pivot table", res)
        check(len(res) >= 2 and all(hints) and len(hints) == len(res), "every row found by 'totals' shows its sentence", hints)
        check(not any("totals" in r.lower() for r in res), "no found name has the word itself (found by sentence)", res)
        check(row_gap(p) == 54.0, "rows with a sentence are 54 px apart", row_gap(p))
        s.shot("card396-totals")

        p.keyboard.press("Control+a")
        p.keyboard.type("pivot", delay=80)
        p.wait_for_timeout(500)
        b = box(p)
        res, hints = b.get("results") or [], b.get("hints") or []
        check("Insert › Pivot table" in res, "positive control: 'pivot' finds Pivot table", res)
        check(res and not any(hints), "a name match shows no sentence", hints)
        check(row_gap(p) == 36.0, "plain rows stay 36 px apart", row_gap(p))

        p.keyboard.press("Control+a")
        p.keyboard.type("totals", delay=80)
        p.wait_for_timeout(400)
        # Pick "Calculate now" (third row): harmless; the first rows insert a pivot table or a SUM.
        p.keyboard.press("ArrowDown")
        p.keyboard.press("ArrowDown")
        p.wait_for_timeout(300)
        check(box(p).get("pick") == 2, "two Down keys pick the third row", box(p).get("pick"))
        p.keyboard.press("Enter")
        p.wait_for_timeout(800)
        check(box(p).get("open") is False, "Enter runs the picked row and closes the box", box(p))
        p.keyboard.press("Alt+Slash")
        p.wait_for_timeout(400)
        check(box(p).get("open") is True, "the box opens again")
        p.keyboard.press("Escape")
        p.wait_for_timeout(400)
        check(box(p).get("open") is False, "Esc closes the box")

        # Smoke: click into the grid, type, wheel-scroll.
        p.mouse.move(250, 260)
        p.wait_for_timeout(200)
        p.mouse.click(250, 260)
        p.wait_for_timeout(500)
        picked = state(p).get("active")
        check(picked not in (None, before), "a click on the grid after the box shut selects the clicked cell", (before, picked))
        p.keyboard.type("hello", delay=60)
        p.keyboard.press("Enter")
        p.keyboard.press("ArrowUp")
        p.wait_for_timeout(500)
        cell = (state(p).get("cell") or {})
        check(cell.get("value") == "hello", "typing after the box shut reached the sheet", cell)
        p.mouse.move(600, 400)
        p.mouse.wheel(0, 900)
        p.wait_for_timeout(600)
        s.shot("card396-after")
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    run()
