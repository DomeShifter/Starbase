#!/usr/bin/env python3
"""Card 642: the help box under the cell while a formula is typed, with real clicks and typed letters.

In SBK_BROWSER (chromium or firefox):
 clicks   typing in the cell and in the formula bar: a click on the box and on its arrow, then typing goes on in the same
          formula; arrow keys still pick cells; the arrow opens and folds; F1 does the same and opens no browser help.
 keys     Tab, Enter and Esc as before; the list of function names has the place to itself.
 places   another sheet, a frozen row, the last row and column, a low window: the box is on screen, never over the cell or bar.
 own      a sum over its own cell says so while it is typed, and the cell shows the error after Enter.
 setting  "Show the answer while typing" off: the help stays, the answer goes; opened is remembered after a reload.
 tap      (Chromium) a tap on the arrow while typing.
 looks    pictures in light and dark.
Args: [CASES comma].  Run by starbase-browser-kit."""
import os, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "clicks,keys,own,places,setting,tap,looks").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
DATA = {"A21": "Ship", "B21": "Where", "C21": "Cost", "A22": "Defiant", "B22": "Home planets", "C22": "40", "A23": "Falcon", "B23": "Trading",
        "C23": "62", "A24": "Rocinante", "B24": "Belt", "C24": "46", "A26": "Notes", "A27": "Fuel", "C27": "18", "A28": "Crew", "C28": "12"}
res = []


def run(case, theme="light"):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme=theme) as s:
        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:300], flush=True)

        box = lambda: s.snapshot("formulaHelp") or {}
        text = lambda: s.snapshot("typing.text")
        target = lambda name: (s.snapshot("targets") or {}).get(name)

        def typed(t):
            subprocess.run(["xdotool", "type", "--delay", "90", t], check=True)
            s.pg.wait_for_timeout(500)

        def is_(what, get, want):
            ok = s.wait_for(lambda: get() == want, secs=6, every=0.2)
            rec(what, ok, f"{get()!r}, not {want!r}")

        def new():
            s.open("sheets")
            for c, v in DATA.items():
                s.hook("cell.set", cell=c, input=v)

        def start(cell, first, bar=False):
            s.key("Escape")
            s.hook("selection.set", cell=cell)
            s.pg.wait_for_timeout(400)
            x, y = s.snapshot("activeXY")
            w, h = s.pg.evaluate("[innerWidth, innerHeight]")
            if not (0 < x < w - 40 and s.snapshot("formulaBar")[3] < y < h - 90):
                # Out of sight: a key brings it into view, as for a person.
                for k in ("Right", "Left") if cell[0] == "A" else ("Left", "Right"): s.key(k)
                s.wait_for(lambda: 0 < s.snapshot("activeXY")[1] < h, secs=5)
            if bar:
                x0, y0, x1, y1 = s.snapshot("formulaBar")
                s.click_xy(x0 + 60, (y0 + y1) / 2)
            else:
                x, y = s.snapshot("activeXY")
                s.click_xy(x, y)
            typed(first)

        def arrow():
            x, y = target("formulahelp:arrow")
            s.click_xy(x, y)

        def body():
            r = box()["rect"]
            s.click_xy(r[0] + 40, r[3] - 8)

        def clear_of(what, cell_xy, bar):
            r = box().get("rect")
            w, h = s.pg.evaluate("[innerWidth, innerHeight]")
            ok = r and r[0] >= 0 and r[1] >= bar[3] - 1 and r[2] <= w and r[3] <= h
            if ok and cell_xy:
                x, y = cell_xy
                ok = not (r[0] <= x <= r[2] and r[1] <= y <= r[3])
            rec(what, ok, f"box {r} cell {cell_xy} bar {bar} window {w}x{h}")

        s.sign_in("ada")
        new()
        if case == "clicks":
            for bar in (False, True):
                w = "formula bar" if bar else "cell"
                start("C25", "=SUM(C22:C24", bar)
                is_(f"{w}: the answer so far", lambda: (box().get("label"), box().get("value")), ("Answer so far:", "148"))
                body(); typed(",")
                is_(f"{w}: typing goes on after a click on the box", text, "=SUM(C22:C24,")
                is_(f"{w}: line 2 explains the next part", lambda: box().get("part"), "number2")
                arrow()
                is_(f"{w}: the arrow opens the box", lambda: box().get("open"), True)
                typed("5")
                is_(f"{w}: and typing goes on", text, "=SUM(C22:C24,5")
                arrow(); typed("0")
                is_(f"{w}: folded, typing goes on", lambda: (box().get("open"), text()), (False, "=SUM(C22:C24,50"))
                s.key("Escape")
            start("C25", "=SUM(")
            arrow(); s.key("Up")
            is_("arrow keys still pick cells after a click on the arrow", text, "=SUM(C24")
            pages = len(s.ctx.pages)
            s.key("F1")
            is_("F1 folds it", lambda: box().get("open"), False)
            s.key("F1")
            is_("F1 opens it", lambda: box().get("open"), True)
            rec("F1 opens no page of the browser", len(s.ctx.pages) == pages and s.pg.evaluate("document.hasFocus()"))
            s.key("F1"); typed(")"); s.key("Return")
            s.hook("selection.set", cell="C25")
            is_("Enter keeps the formula", lambda: s.snapshot("cell.input"), "=SUM(C24)")
        if case == "keys":
            start("D22", "=SUM(C22, AVERAG")
            rec("the list of names is open and the box is away", not box(), box())
            s.key("Tab")
            is_("Tab takes the name", text, "=SUM(C22, AVERAGE(")
            is_("and the box is back for it", lambda: box().get("function"), "AVERAGE")
            typed("C23))"); s.key("Tab")
            is_("Tab ends the edit one cell to the right", lambda: (s.snapshot("active"), text()), ("E22", None))
            start("D23", "=SUM(C22"); s.key("Escape")
            is_("Esc drops the edit", lambda: (text(), s.snapshot("cell.input") or ""), (None, ""))
            rec("and the box with it", not box(), box())
            start("D24", "=TEXT(C22,\"0.0")
            is_("the function stays inside quotes", lambda: (box().get("function"), box().get("part")), ("TEXT", "format_text"))
            s.key("Escape")
            start("D24", "=C22*2")
            is_("a formula without a function: only the answer", lambda: (box().get("function"), box().get("value")), (None, "80"))
            s.key("Escape")
        if case == "own":
            for bar in (False, True):
                w = "formula bar" if bar else "cell"
                s.hook("cell.set", cell="C25", input="")
                start("C25", "=SUM(C22:C24", bar)
                is_(f"{w}: the cells above it", lambda: (box().get("label"), box().get("value")), ("Answer so far:", "148"))
                s.key("BackSpace"); typed("5")
                is_(f"{w}: with its own cell in it", lambda: (text(), box().get("value")), ("=SUM(C22:C25", "uses its own cell"))
                typed(")"); s.key("Return")
                s.hook("selection.set", cell="C25")
                is_(f"{w}: and Enter gives the error", lambda: (s.snapshot("cell.input"), s.snapshot("cell.value")), ("=SUM(C22:C25)", "#CIRC!"))
        if case == "places":
            bar = s.snapshot("formulaBar")
            s.hook("home.insertSheet"); s.hook("sheet.activate", sheet=0)
            start("C25", "=SUM(")
            tab = target("Sheet2")
            if tab:
                s.click_xy(*tab)
                is_("another sheet is shown while typing", lambda: s.snapshot("sheetIndex"), 1)
                clear_of("another sheet: the box is under the formula bar", None, bar)
                rec("close under it", abs(box()["rect"][1] - bar[3]) < 12, (box(), bar))
            else:
                rec("the second sheet's tab is found", False, sorted(s.snapshot("targets") or {})[:80])
            s.key("Escape"); s.hook("sheet.activate", sheet=0)
            s.hook("view.freezeTopRow")
            for open_ in (False, True):
                for cell in ("B1", "Z1000", "Z1", "A1000"):
                    start(cell, "=VLOOKUP(")
                    if bool(box().get("open")) != open_: s.key("F1")
                    s.pg.wait_for_timeout(400)
                    clear_of(f"{cell} {'opened' if open_ else 'folded'}: nothing is covered", s.snapshot("activeXY"), bar)
                    if cell in ("B1", "Z1000"): s.shot(f"{BR}-{cell}-{'open' if open_ else 'folded'}")
                    s.key("Escape")
            start("C5", "x"); s.key("Escape")
            s.pg.set_viewport_size({"width": 1000, "height": 480}); s.pg.wait_for_timeout(800)
            start("C5", "=VLOOKUP(")
            clear_of("a low window: it scrolls inside", s.snapshot("activeXY"), s.snapshot("formulaBar"))
            s.shot(f"{BR}-low-window"); s.key("F1"); s.key("Escape")
        if case == "setting":
            start("C25", "=SUM("); arrow()
            is_("opened", lambda: box().get("open"), True)
            s.key("Escape"); s.pg.wait_for_timeout(1500); new()
            start("C25", "=SUM(C22")
            is_("still open after a reload", lambda: box().get("open"), True)
            s.key("F1"); s.key("Escape")
            s.pg.wait_for_timeout(800)
            def switch():
                """The switch in File > Settings, with real clicks."""
                s.key("Escape")
                s.click_xy(*target("File")); s.pg.wait_for_timeout(500)
                s.click_xy(*target("Settings")); s.pg.wait_for_timeout(1200)
                for way in ("Suggestions", "settings:sheets.suggest"):
                    if not target("settings:answerpreview") and target(way): s.click_xy(*target(way))
                at = target("settings:answerpreview")
                print("NOTE settings targets:", [k for k in s.snapshot("targets") if len(k) < 40][:70] if not at else at, flush=True)
                s.shot(f"{BR}-settings")
                s.click_xy(*at); s.key("Escape"); s.pg.wait_for_timeout(1500)
            switch()
            new(); start("C25", "=SUM(C22:C24")
            is_("answer off: the help says what the part means", lambda: (box().get("label"), box().get("value")), ("The first number or range to add.", None))
            s.key("Escape")
            switch()
            start("C25", "=SUM(C22:C24")
            is_("switched on again: the answer is back", lambda: box().get("value"), "148")
            s.key("Escape")
        if case == "looks":
            # Room for the opened box under row 25; from row 34 it still opens upwards.
            s.pg.set_viewport_size({"width": 1280, "height": 1100}); s.pg.wait_for_timeout(800)
            for name, first in (("started", "=SUM("), ("typing", "=SUM(C22:C24"), ("no-function", "=C22*2"), ("mistake", "=C22/D1"), ("own-cell", "=SUM(C22:C25"), ("vlookup", "=VLOOKUP(A23")):
                start("C25", first); s.shot(f"{theme}-{name}")
                if name in ("typing", "vlookup"):
                    s.key("F1"); s.pg.wait_for_timeout(400); s.shot(f"{theme}-{name}-open"); s.key("F1")
                s.key("Escape")
            start("C25", "=SUM(C22:C24)*2"); s.key("Return")
            s.hook("selection.set", cell="C25"); s.key("F2")
            for _ in range(2): s.key("Left")
            for _ in range(12): s.key("shift+Left")
            is_("part selected", lambda: (box().get("label"), box().get("value")), ("Selected part:", "148"))
            s.shot(f"{theme}-selected"); s.key("Escape")
            start("C34", "=VLOOKUP(A23"); s.key("F1"); s.pg.wait_for_timeout(400); s.shot(f"{theme}-bottom-open"); s.key("F1"); s.key("Escape")
        if case == "tap" and BR == "chromium":
            state = s.ctx.storage_state()
            ctx = s.b.new_context(viewport={"width": 1280, "height": 800}, has_touch=True, storage_state=state)
            s.pg = ctx.new_page(); new()
            start("C25", "=SUM(C22")
            x, y = target("formulahelp:arrow")
            s.pg.touchscreen.tap(x, y); s.pg.wait_for_timeout(600)
            is_("a tap on the arrow opens the box", lambda: box().get("open"), True)
            typed(",5")
            is_("and typing goes on", text, "=SUM(C22,5")
            s.key("F1"); s.key("Escape")


for c in CASES:
    for t in (("light", "dark") if c == "looks" else ("light",)):
        try:
            run(c, t)
        except Exception as e:
            res.append(False)
            print(f"FAIL [{BR}] {c}: stopped: {type(e).__name__} {str(e)[:300]}", flush=True)
print("RESULT", "PASS" if res and all(res) else "FAIL", f"{sum(res)}/{len(res)}", flush=True)
sys.exit(0 if res and all(res) else 1)
