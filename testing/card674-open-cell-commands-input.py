#!/usr/bin/env python3
"""Card 674 with a real mouse and real keys: text typed in a cell without Enter, and then a menu, the toolbar, a header's
or a cell's right-click menu, SUM, Undo, "+" or "Heads up!". What was typed is in its own row afterwards, or still in the open
cell; it is never in another row, replaced or gone. Last: a key and a letter that reach a busy page in one frame.
Run:  card674-open-cell-commands-input.py [--testn N] [--browser chromium|firefox] [--only WORD]
      Shots: shots/card674-*.png. Exit 1 on a FAIL, 3 = can't judge."""
import argparse, json, os, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session

NEEDS = {}
NAMES = ["Pears", "Dates", "Apples", "Quinces", "Lemons"]
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:400], flush=True)
    if not ok:
        failed.append(name)
    return ok


def targets(s): return s.snapshot("targets") or {}
def text(s): return (s.snapshot("typing") or {}).get("text")


def at(s, cell):
    """Where a cell is; for a test that has no cell open."""
    s.hook("selection.set", range=cell)
    time.sleep(0.3)
    return s.snapshot("activeXY")


def cells(s):
    """What the sheet holds, by row; the selection goes, so only with no cell open."""
    s.hook("selection.set", range="A1:F14")
    time.sleep(0.3)
    return {a: t for a, t in s.snapshot("cells") or [] if t}


def row_of(c, name): return next((a[1:] for a, t in c.items() if a[0] == "A" and t == name), None)


def fresh(s):
    s.open("sheets")
    s.need(s.wait_for(lambda: "menu:File" in targets(s), 40), "a new spreadsheet")
    s.hook("range.setValues", range="A1:B5", values=[[n, str(i + 1)] for i, n in enumerate(NAMES)], parse=True)


def typing(s, cell, words):
    x, y = at(s, "A9")
    s.click_xy(x, y)
    place = at(s, cell)
    s.click_xy(*place)
    s.pg.keyboard.type(words, delay=30)
    s.need(s.wait_for(lambda: text(s) == words, 5), f"{words} is in the open cell", text(s))


def click(s, label):
    s.need(s.wait_for(lambda: label in targets(s), 6), f"{label} is there", sorted(targets(s)))
    x, y = targets(s)[label][:2]
    s.click_xy(x, y, settle=0.7)


def menu(s, *path):
    for step in path:
        click(s, step)


def done(s):
    """Whatever is still open is entered the way a person would."""
    if text(s) is not None:
        s.key("Return")


def menus(s):
    for what, path in [("Insert row above", ["menu:Insert", "submenu:Rows", "Insert row above"]), ("Move row up", ["menu:Edit", "submenu:Move", "Row up"]),
                       ("Sort", ["menu:Data", "submenu:Sort sheet", "Sort sheet by column C (A to Z)"]), ("Freeze", ["menu:View", "submenu:Freeze", "1 row"])]:
        fresh(s)
        words = "3" if what == "Sort" else "typed"
        if what == "Sort":
            s.hook("range.setValues", range="C1:C5", values=[["5"], ["1"], ["4"], [""], ["2"]], parse=True)
        typing(s, "C4", words)
        menu(s, *path)
        s.shot(f"card674-menu-{what.replace(' ', '')}")
        done(s)
        c = cells(s)
        if what == "Sort":
            check("menu Sort: sorted with the number just typed", [c.get(f"A{n}") for n in range(1, 6)] == ["Dates", "Lemons", "Quinces", "Apples", "Pears"], c)
        check(f"menu {what}: the text is in the row of Quinces", c.get("C" + (row_of(c, "Quinces") or "0")) == words and [t for a, t in c.items() if a[0] == "C"].count(words) == 1, c)


def right_clicks(s):
    row = {"above": 5, "delete": 7}
    for what, where, pick, after in [("row header, Delete row", "header", "delete", "3"), ("row header, Insert 1 row above", "header", "above", "5"),
                                     ("cell, Insert 1 row above", "cell", "above", "5")]:
        fresh(s)
        a = at(s, "A2")
        typing(s, "C4", "typed")
        x, y = (18, a[1]) if where == "header" else a
        s.right_click_xy(x, y)
        time.sleep(0.6)
        name = what.replace(" ", "").replace(",", "-")
        s.shot(f"card674-rc-{name}-open")
        # The rows of these menus have no names for a test: 32 px each, a line above "Insert".
        # A cell's menu is as high as the page, so it stands at the top of it.
        s.click_xy(x + 60, y + MENU_TOP + 32 * (row[pick] - 1) + 16 + MENU_LINE if where == "header" else CELL_MENU_ABOVE)
        s.shot(f"card674-rc-{name}")
        done(s)
        c = cells(s)
        check(f"right-click {what}: the row really moved", row_of(c, "Quinces") == after, c)
        check(f"right-click {what}: the text is in the row of Quinces", c.get("C" + after) == "typed" and list(c.values()).count("typed") == 1, c)


MENU_TOP, MENU_LINE = 8, 9
CELL_MENU_ABOVE = 228


def headers(s):
    fresh(s)
    a = at(s, "A2")
    typing(s, "C4", "typed")
    s.click_xy(18, a[1])
    s.shot("card674-header-click")
    done(s)
    c = cells(s)
    check("a click on a row header enters the text in its cell", c.get("C4") == "typed" and list(c.values()).count("typed") == 1, c)


def sums(s):
    fresh(s)
    typing(s, "C4", "=(1+2)*")
    menu(s, "toolbar:Functions", "SUM")
    s.shot("card674-sum")
    now = text(s) or ""
    check("SUM goes into the open formula, at the cursor", now.startswith("=(1+2)*SUM("), now)
    s.pg.keyboard.type("B1,B2)", delay=30)
    s.key("Return")
    c = cells(s)
    check("and it can be finished by typing on", c.get("C4") in ("9", "=(1+2)*SUM(B1,B2)"), c)
    fresh(s)
    typing(s, "C4", "typed")
    menu(s, "toolbar:Functions", "SUM")
    s.shot("card674-sum-text")
    for _ in range(3):
        s.key("Escape", settle=0.4)
    c = cells(s)
    check("SUM over typed words keeps the words", c.get("C4") == "typed", c)


def undo(s):
    fresh(s)
    typing(s, "C1", "first")
    s.key("Return")
    typing(s, "C4", "typed")
    click(s, "toolbar:undo")
    s.shot("card674-undo")
    still = text(s)
    check("Undo leaves the cell open", still is not None and "typed".startswith(still), still)
    for _ in range(4):
        click(s, "toolbar:undo")
    s.key("Escape")
    c = cells(s)
    check("Undo takes back no earlier entry", c.get("C1") == "first", c)


def plus(s):
    fresh(s)
    a, b = at(s, "A2"), at(s, "C6")
    typing(s, "C4", "typed")
    click(s, "tabs:add")
    s.need(s.wait_for(lambda: s.snapshot("sheetIndex") == 1, 6), "the new sheet is on the screen")
    s.pg.keyboard.type("new", delay=60)
    s.shot("card674-plus")
    s.key("Return")
    s.click_xy(*b)
    s.click_xy(*a)
    check("+: a click stays on the new sheet", s.snapshot("sheetIndex") == 1, s.snapshot("sheet"))
    c = cells(s)
    check("+: what is typed next is in the new sheet", "new" in c.values(), c)
    s.hook("sheet.activate", sheet=0)
    c = cells(s)
    check("+: the text is in its cell on the old one", c.get("C4") == "typed" and "new" not in c.values(), c)


def heads_up(s):
    fresh(s)
    s.hook("formulas.defineName", name="_sc_protect1", refersTo="=Sheet1!$C$1:$C$9", comment=json.dumps({"d": "Totals", "warn": True}), force=True)
    s.click_xy(*at(s, "A9"))
    s.click_xy(*at(s, "C4"))
    s.pg.keyboard.type("125.50", delay=60)
    time.sleep(0.8)
    s.shot("card674-headsup")
    s.key("Tab")
    s.shot("card674-headsup-tab")
    click(s, "Edit anyway") if "Edit anyway" in targets(s) else s.click_xy(*HEADS_UP_YES)
    s.shot("card674-headsup-yes")
    s.pg.keyboard.type("7", delay=60)
    s.key("Return")
    c = cells(s)
    check("Heads up!: every letter is in the cell", c.get("C4") in ("125.507", "=125.507"), c)


HEADS_UP_YES = (817, 476)


def busy(s):
    for what, key, cell in [("Ctrl+Home", "Control+Home", "A1"), ("Down", "ArrowDown", "D10")]:
        for n in range(3):
            fresh(s)
            s.hook("cell.set", cell="A1", input="")
            s.click_xy(*at(s, "D9"))
            # The page is busy for a second: what is pressed meanwhile waits, and is given to it in one go.
            s.pg.evaluate("() => { setTimeout(() => { const t = performance.now(); while (performance.now() - t < 1500); }, 150) }")
            time.sleep(0.4)
            if what == "Ctrl+Home":
                os.system("xdotool key ctrl+Home x")
            else:
                os.system("xdotool key Down x")
            time.sleep(2.2)
            s.pg.keyboard.type("7y", delay=120)
            s.key("Return")
            c = cells(s)
            want = {cell: "x7y"}
            got = {a: t for a, t in c.items() if t not in NAMES and a[0] != "B"}
            check(f"busy page, {what} and letters, try {n + 1}", got == want, got)


def quick(s):
    """Letters and a whole click while the page is held up. The page takes the letters and the press in
    one go; it runs once more for the release of a mouse button. All three in one go: see tap."""
    for what in ["cell, right", "cell", "row header", "column header", "filter button", "+"]:
        for n in range(2):
            fresh(s)
            a = at(s, "A2")
            typing(s, "C4", "ty")
            t = targets(s)
            where = {"row header": (18, a[1]), "column header": (a[0], a[1] - HEADER_ABOVE_A2), "filter button": t.get("toolbar:filter_alt", ())[:2],
                     "+": t.get("tabs:add", ())[:2]}.get(what, a)
            s.need(where, f"{what} is on the screen")
            s._at(*where)
            time.sleep(0.4)
            s.pg.evaluate("() => { setTimeout(() => { const t = performance.now(); while (performance.now() - t < 1500); }, 150) }")
            time.sleep(0.4)
            os.system("xdotool type --delay 5 pe; xdotool click " + ("3" if "right" in what else "1"))
            time.sleep(2.2)
            s.shot(f"card674-quick-{what.replace(', ', '-').replace(' ', '')}")
            if what == "cell, right":
                s.click_xy(a[0] + 60, CELL_MENU_ABOVE)  # Insert 1 row above
            if what == "+":
                new = s.snapshot("sheetIndex")
                c = cells(s)
                check(f"quick click, +, try {n + 1}: the new sheet is empty", new == 1 and not c, (new, c))
                s.hook("sheet.activate", sheet=0)
            else:
                done(s)
            c = cells(s)
            row = "5" if what == "cell, right" else "4"
            names = sorted(t for a, t in c.items() if a[0] == "A")
            check(f"quick click, {what}, try {n + 1}: every letter in its cell, nothing replaced", c.get("C" + row) == "type" and names == sorted(NAMES), c)


def tap(s):
    """Letters and a whole tap in one go. The keys are real; the tap is made in the page as the last key comes up."""
    if s.b.browser_type.name != "chromium":
        return print("tap: left out, Firefox on a desktop has no touch events", flush=True)
    for what in ["cell", "row header", "column header", "filter button", "+"]:
        fresh(s)
        a = at(s, "A2")
        typing(s, "C4", "ty")
        t = targets(s)
        where = {"row header": (18, a[1]), "column header": (a[0], a[1] - HEADER_ABOVE_A2), "filter button": t.get("toolbar:filter_alt", ())[:2],
                 "+": t.get("tabs:add", ())[:2]}.get(what, a)
        s.need(where, f"{what} is on the screen")
        s.pg.evaluate("""([x, y]) => {
            const on = document.querySelector("canvas");
            window.addEventListener("keyup", e => {
                if (e.key !== "e") return;
                const touch = new Touch({ identifier: 7, target: on, clientX: x, clientY: y });
                const send = (kind, down) => on.dispatchEvent(new TouchEvent(kind, { bubbles: true, cancelable: true, touches: down, targetTouches: down, changedTouches: [touch] }));
                send("touchstart", [touch]);
                send("touchend", []);
                window.tapped = true;
            }, { capture: true });
            setTimeout(() => { const t = performance.now(); while (performance.now() - t < 1500); }, 150);
        }""", list(where))
        time.sleep(0.4)
        os.system("xdotool type --delay 5 pe")
        time.sleep(2.2)
        s.need(s.pg.evaluate("() => window.tapped === true"), "the tap was made")
        s.shot(f"card674-tap-{what.replace(' ', '')}")
        if what == "+":
            new = s.snapshot("sheetIndex")
            c = cells(s)
            check("tap, +: the new sheet is empty", new == 1 and not c, (new, c))
            s.hook("sheet.activate", sheet=0)
        else:
            done(s)
        c = cells(s)
        names = sorted(t for a, t in c.items() if a[0] == "A")
        check(f"tap, {what}: every letter in its cell, nothing replaced", c.get("C4") == "type" and names == sorted(NAMES), c)


HEADER_ABOVE_A2 = 32


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--only")
    o = ap.parse_args()
    with Session(o.browser, testn=o.testn, outdir="shots", theme="light") as s:
        with s.setup("sign in"):
            s.sign_in("ada", "adapassword")
        for part in [menus, right_clicks, headers, sums, undo, plus, heads_up, busy, quick, tap]:
            if o.only and o.only not in part.__name__:
                continue
            try:
                part(s)
            except Exception as e:  # one part must not hide the others
                s.shot(f"card674-{part.__name__}-FAILED")
                check(f"{part.__name__} finished", False, repr(e))
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
