#!/usr/bin/env python3
"""Card 645: Replace in Sheets never changes more than the person can see (real keys and clicks in the Find bar, Ctrl+H).
setup: ada's new spreadsheet, shared with bob, open in both browsers. A1 = 3.14159 shown as 3.14, A2 = the TEXT 0012, A3 = "cat", A4 = "cats";
"cat" stands on a hidden sheet too, and in a hidden row (A6). B1:B2 = text and number to change as always.
 1. A1, 3 -> 4, Replace: A1 stays 3.14159 (it became 4.14).
 2. A2, 2 -> 3, Replace: A2 is the text 0013 (it became the number 13).
 3. cat -> dog, Replace all, All sheets: A3 and A4 change, the hidden row and the hidden sheet don't.
 4. 7 -> 8, Replace all: the text "item 7" and the number 17 change, the number is still a number.
 5. keep -> lose, Replace all, Range "Shet9!C1" (no such sheet): C1 of the open sheet stays (it was changed).
Every result is read in ada's window, in bob's window, and from the saved .xlsx (its XML: the kind of value and the value). What was read is printed.
Pictures: the bar after a Replace all with many reasons, more than 100 cells and bob in the file, light and dark.
Run: starbase-browser-kit run JOB testing/card645-sheets-replace-safe-input.py [firefox]"""
import copy
import io
import os
import re
import sys
import time
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}


def cells_in(data):
    """{sheet name: {cell: (kind, value)}} of an .xlsx, kind "text" or "number"."""
    z = zipfile.ZipFile(io.BytesIO(data))
    xml = lambda n: z.read(n).decode("utf-8")
    words = lambda x: "".join(re.findall(r"<t(?: [^>]*)?>([^<]*)</t>", x))
    shared = [words(x) for x in re.findall(r"<si>(.*?)</si>", xml("xl/sharedStrings.xml"), re.S)] if "xl/sharedStrings.xml" in z.namelist() else []
    rels = {}
    for r in re.findall(r"<Relationship [^>]*>", xml("xl/_rels/workbook.xml.rels")):
        rels[re.search(r'Id="([^"]*)"', r)[1]] = re.search(r'Target="([^"]*)"', r)[1]
    out = {}
    for s in re.findall(r"<sheet [^>]*>", xml("xl/workbook.xml")):
        name, rid = re.search(r'name="([^"]*)"', s)[1], re.search(r'r:id="([^"]*)"', s)[1]
        path = rels[rid].lstrip("/")
        sheet, cells = xml(path if path.startswith("xl/") else "xl/" + path), {}
        for attrs, body in re.findall(r"<c ([^>]*[^/])>(.*?)</c>", sheet, re.S):
            at, kind = re.search(r'r="([A-Z]+\d+)"', attrs)[1], re.search(r' t="([^"]*)"', " " + attrs)
            kind, v = kind[1] if kind else "n", re.search(r"<v>([^<]*)</v>", body)
            if kind == "inlineStr":
                cells[at] = ("text", words(body))
            elif v:
                cells[at] = ("text", shared[int(v[1])]) if kind == "s" else ("number" if kind == "n" else kind, v[1])
        out[name] = cells
    return out


def run(browser, base):
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} | read: {detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})

        def shown(name):
            return name in (s.snapshot("targets") or {})

        def on_screen(who, a):
            """{cell: input} of the filled cells of a range on the open sheet, read in that person's window."""
            who.hook("selection.set", range=a)
            who.wait_for(lambda: who.snapshot("active") == a.split(":")[0], secs=5)
            return {c: t for c, t in (who.snapshot("cells") or []) if t != ""}

        def in_file(want, secs=25):
            """The saved file's cells, once `want` ((sheet, cell, (kind, value)) each) stands in it, else as they last were."""
            end = time.time() + secs
            while True:
                r = s.pg.request.get(f"{s.base}/api/files/{fid}")
                s.need(r.ok, "the file can be read", r.status)
                got = cells_in(r.body())
                if time.time() > end or all(got.get(sh, {}).get(c) == w for sh, c, w in want):
                    return got
                time.sleep(1)

        def replace(find, new, button, area=None):
            """Ctrl+H, both boxes typed, where to search, one press."""
            s.pg.bring_to_front()
            s.key("ctrl+h", settle=1.0)
            s.need(s.wait_for(lambda: shown("find:with"), secs=8), "the bar opens with Replace")
            for box, text in (("find:box", find), ("find:with", new)):
                s.click_text(box)
                s.key("ctrl+a", settle=0.2)
                s.pg.keyboard.type(text, delay=60)
                time.sleep(0.3)
            where = "Range" if area else "All sheets"
            if not shown("select:find_scope"):
                s.click("find:options", expect=lambda: shown("select:find_scope"))
            s.click("select:find_scope", expect=lambda: shown(f"select:find_scope:{where}"))
            s.click(f"select:find_scope:{where}", expect=lambda: not shown(f"select:find_scope:{where}"))
            if area:
                s.click_text("find:range")
                s.pg.keyboard.type(area, delay=60)
                time.sleep(0.3)
            s.click_text(button)
            time.sleep(1.2)

        def done():
            s.click_text("find:close")
            s.need(s.wait_for(lambda: not shown("find:close"), secs=6), "the bar closes")

        def check(name, sheet_cells, a, want):
            """`sheet_cells`: what the file must hold; `want`: what both windows must show in range `a`."""
            for who, label in ((s, "ada"), (bob, "bob")):
                who.wait_for(lambda: on_screen(who, a) == want, secs=8)
                got = on_screen(who, a)
                ok(f"{name} ({label}'s window)", got == want, got)
            got = in_file(sheet_cells)
            read = {f"{sh}!{c}": got.get(sh, {}).get(c) for sh, c, _ in sheet_cells}
            ok(f"{name} (saved file)", all(got.get(sh, {}).get(c) == w for sh, c, w in sheet_cells), read)

        with s.setup():
            s.sign_in("ada")
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
            first = s.snapshot("sheet")
            s.hook("cell.set", cell="A1", input="3.14159")
            s.hook("home.numberFormat", range="A1", code="0.00")
            s.hook("range.setValues", range="A2", values=[["0012"], ["cat"], ["cats"]], parse=False)
            s.hook("cell.set", cell="A6", input="cat")
            s.hook("home.hideRows", rows="6:6")
            s.hook("cell.set", cell="B1", input="item 7")
            s.hook("cell.set", cell="B2", input="17")
            s.hook("cell.set", cell="C1", input="keep")
            s.hook("home.insertSheet")
            other = s.snapshot("sheet")
            s.need(other and other != first, "a second sheet", other)
            s.hook("cell.set", cell="A1", input="cat")
            s.hook("sheet.hide", sheet=other)
            s.need(s.wait_for(lambda: s.snapshot("sheet") == first, secs=5), "the first sheet is open", s.snapshot("sheet"))
            s.need(s.wait_for(lambda: s.snapshot("live") and s.snapshot("saveStatus") == "Saved", secs=30), "live and saved", s.snapshot("saveStatus"))
            fid = s.snapshot("fileId")
            r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data={"people": {"bob": "edit"}})
            s.need(r.ok, "shared with bob", r.status)
            ctxb = s.b.new_context(viewport={"width": 1280, "height": 800})
            r = ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"})
            s.need(r.ok, "bob signs in", r.status)
            bob = copy.copy(s)
            bob.ctx, bob.pg, bob.user = ctxb, ctxb.new_page(), "bob"
            bob.open("sheets", path=f"/?file={fid}&test")
            before = {"A1": "3.14159", "A2": "0012", "A3": "cat", "A4": "cats", "A6": "cat"}
            s.need(bob.wait_for(lambda: on_screen(bob, "A1:A6") == before, secs=30), "bob sees the cells", on_screen(bob, "A1:A6"))
            start = [(first, "A1", ("number", "3.14159")), (first, "A2", ("text", "0012")), (first, "A6", ("text", "cat")), (other, "A1", ("text", "cat"))]
            got = in_file(start)
            s.need(all(got.get(sh, {}).get(c) == w for sh, c, w in start), "the file holds what was put in", got)
            s.pg.bring_to_front()

        # Smoke: click into the grid, wheel down and up.
        s.click_xy(700, 600)
        ok("smoke: click selects a cell", s.wait_for(lambda: s.snapshot("active") not in (None, "A1"), secs=6), s.snapshot("active"))
        s.pg.mouse.wheel(0, 400)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)

        # 1. A rounded number keeps what is behind it.
        on_screen(s, "A1")
        replace("3", "4", "find:replace")
        s.shot(f"{browser}-c645-1-rounded")
        done()
        check("3.14159 shown as 3.14, 3 -> 4", [(first, "A1", ("number", "3.14159"))], "A1", {"A1": "3.14159"})

        # 2. Text stays text, with its zeros.
        on_screen(s, "A2")
        replace("2", "3", "find:replace")
        done()
        check("the text 0012, 2 -> 3", [(first, "A2", ("text", "0013"))], "A2", {"A2": "0013"})

        # 3. Replace all leaves what nobody can see.
        replace("cat", "dog", "find:all")
        s.shot(f"{browser}-c645-3-hidden-light")
        done()
        check("cat -> dog, Replace all, the cells in sight", [(first, "A3", ("text", "dog")), (first, "A4", ("text", "dogs"))], "A3:A4", {"A3": "dog", "A4": "dogs"})
        check("cat -> dog, Replace all, the hidden row and sheet", [(first, "A6", ("text", "cat")), (other, "A1", ("text", "cat"))], "A6", {"A6": "cat"})

        # 4. What always worked still does.
        replace("7", "8", "find:all")
        done()
        check("7 -> 8, Replace all, text and a number", [(first, "B1", ("text", "item 8")), (first, "B2", ("number", "18"))], "B1:B2", {"B1": "item 8", "B2": "18"})

        # 5. A misspelt sheet name is not the sheet on screen.
        replace("keep", "lose", "find:all", area="Shet9!C1")
        s.shot(f"{browser}-c645-5-range")
        done()
        check("keep -> lose, Replace all in Shet9!C1", [(first, "C1", ("text", "keep"))], "C1", {"C1": "keep"})

        print(f"SBK browser: {browser}", flush=True)
    for theme in ("light", "dark"):
        pictures(browser, base, fid, other, theme, ok)
    return wrong


def pictures(browser, base, fid, other, theme, ok):
    """The bar with the longest realistic sentence: many reasons, more than 100 cells, bob in the file."""
    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.sign_in("ada")
        ctxb = s.b.new_context(viewport={"width": 1280, "height": 800})
        s.need(ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"}).ok, "bob signs in")
        ctxb.new_page().goto(f"{s.base}/?file={fid}&test")
        s.open("sheets", path=f"/?file={fid}&test")
        s.need(s.wait_for(lambda: s.snapshot("live") and s.snapshot("peers"), secs=40), "the file is open, with bob")
        s.pg.bring_to_front()
        s.hook("range.setValues", range="E1", values=[["item 5"]] * 120)
        for c, v, code in (("F1", 5, "£0"), ("F2", 15, "£0"), ("F3", 5.123, "0"), ("F4", 5.25, "0"), ("F5", 46157, "d mmm yyyy")):
            s.hook("range.setValues", range=c, values=[[v]])
            s.hook("home.numberFormat", range=c, code=code)
        s.hook("cell.set", cell="F7", input="=5*1")
        s.hook("cell.set", cell="F6", input="item 5")
        s.hook("cell.set", cell="A1", input="5", sheet=other)
        # A click first: bob's page was opened last, and in Firefox the keys still went there.
        s.click_xy(700, 600)
        s.key("ctrl+h", settle=1.0)
        s.need(s.wait_for(lambda: "find:with" in (s.snapshot("targets") or {}), secs=8), "the bar opens with Replace")
        s.click("find:options", expect=lambda: "select:find_scope" in (s.snapshot("targets") or {}))
        s.click("select:find_scope", expect=lambda: "select:find_scope:All sheets" in (s.snapshot("targets") or {}))
        s.click_text("select:find_scope:All sheets")
        time.sleep(0.5)
        s.click_text("find:box")
        s.key("ctrl+a", settle=0.2)
        s.pg.keyboard.type("5", delay=60)
        s.click_text("find:with")
        s.pg.keyboard.type("6", delay=60)
        s.click_text("find:all")
        time.sleep(1.5)
        s.shot(f"{browser}-c645-window-{theme}")
        s.click_text("find:close")
        s.hook("selection.set", range="E120")
        s.wait_for(lambda: s.snapshot("active") == "E120", secs=5)
        got = (s.snapshot("cell") or {}).get("input")
        ok(f"121 cells, {theme} window", got == "item 6", got)


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
