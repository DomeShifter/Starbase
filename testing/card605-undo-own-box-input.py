#!/usr/bin/env python3
"""Card 605: Ctrl+Z and Ctrl+Y in a text box that saves at once never bring the words of another thing.
Real mouse and keys, a fresh account per run. What is checked is what was SAVED (Notes: after a reload; Sheets: the
file on the server), not only what the box shows.
notes:   Alpha edited, then Ctrl+Z three times in Beta's title and text; Ctrl+Y with two notes that read the same;
         the rows of two lists; the box "Take a note" after a note was added.
rules:   a second validation rule, a second colour rule, the other chart title: Ctrl+Z once in the new, empty box (more
         of them would empty it again, and hide the fault).
control: type, wait, type, wait, Ctrl+Z (and Ctrl+Y) in the same box works as ever.
photos:  two captions, both typed by hand: only reported (SEEN), this card does not change Photos.
Run: starbase-browser-kit run JOB testing/card605-undo-own-box-input.py [firefox] [--only notes,validation]"""
import io
import os
import re
import sys
import time
import traceback
import zipfile
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from notes_common import open_session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
STEP = 1.6  # an undo step is made after a second of rest


def run(browser, only=()):
    wrong = []
    tag = f"[{browser}]"

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"{tag} {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"{tag} {name} {'' if cond else detail}", flush=True)

    with open_session(browser) as s:
        s.pg.set_viewport_size({"width": 1600, "height": 900})
        targets = lambda: s.snapshot("targets") or {}  # noqa: E731

        def click(name):
            s.need(s.wait_for(lambda: name in targets(), secs=10), f"{name} is there", sorted(targets())[:60])
            time.sleep(0.4)
            s.click_xy(*targets()[name])
            time.sleep(0.5)

        def write(text):
            s.pg.keyboard.type(text, delay=40)
            time.sleep(STEP)

        def keys(k, times=1):
            for _ in range(times):
                s.pg.keyboard.press(k)
                time.sleep(0.4)

        # ---- Notes
        def saved():
            """Every note as the server has it: reload, then read."""
            time.sleep(3)
            s.pg.reload()
            s.need(s.wait_for(lambda: (s.snapshot("home.notes") or {}).get("notes"), secs=60), "the notes are there again")
            time.sleep(1)
            return s.snapshot("home.notes")["notes"]

        def note(title, which=0):
            at = [i for i, n in enumerate(s.snapshot("home.notes")["notes"]) if n["title"] == title]
            s.need(len(at) > which, f"the note {title} is there", s.snapshot("home.notes.notes"))
            click(f"notes:card:{at[which]}")
            time.sleep(1)

        def add(title, text):
            click("notes:new-text")
            write(text)
            click("notes:new-title")
            write(title)
            click("notes:add")
            s.need(s.wait_for(lambda: title in [n["title"] for n in (s.snapshot("home.notes") or {}).get("notes") or []], secs=10), f"{title} is added")
            time.sleep(1)

        def done():
            click("notes:note-done")
            time.sleep(1.5)

        def by(title):
            return [n for n in saved() if n["title"] == title]

        def notes():
            s.open("drive")
            time.sleep(3)
            click("bar:logo")
            click("bar:app:notes")
            time.sleep(3)
            add("AlphaTitle", "AlphaBody")
            add("BetaTitle", "BetaBody")

            note("AlphaTitle")
            click("notes:note-text")
            keys("Control+End")
            write(" one")
            write(" two")
            keys("Control+z")
            done()
            got = by("AlphaTitle")
            ok("notes control: Ctrl+Z takes back the last words only", [n["text"] for n in got] == ["AlphaBody one"], got)
            note("AlphaTitle")
            click("notes:note-text")
            keys("Control+End")
            write(" three")
            keys("Control+z")
            time.sleep(0.4)
            keys("Control+y")
            done()
            got = by("AlphaTitle")
            ok("notes control: Ctrl+Y brings them back", [n["text"] for n in got] == ["AlphaBody one three"], got)

            note("AlphaTitle")
            click("notes:note-title")
            keys("End")
            write(" edit")
            click("notes:note-text")
            keys("Control+End")
            write(" edit")
            done()
            note("BetaTitle")
            click("notes:note-title")
            keys("Control+z", 3)
            click("notes:note-text")
            keys("Control+z", 3)
            time.sleep(1)
            s.shot(f"{browser}-c605-notes-beta")
            done()
            got = [(n["title"], n["text"]) for n in saved()]
            ok("notes: Ctrl+Z in Beta leaves Beta's title and text", ("BetaTitle", "BetaBody") in got, got)
            ok("notes: Alpha keeps its own", ("AlphaTitle edit", "AlphaBody one three edit") in got, got)

            add("SameA", "Same")
            add("SameB", "Same")
            note("SameA")
            click("notes:note-text")
            keys("Control+End")
            write(" more")
            keys("Control+z")
            done()
            note("SameB")
            click("notes:note-text")
            keys("Control+y", 2)
            time.sleep(1)
            done()
            got = by("SameB")
            ok("notes: Ctrl+Y brings nothing from another note", [n["text"] for n in got] == ["Same"], got)

            for t in ("ListA", "ListB"):
                add(t, t + " row")
                note(t)
                click("notes:note-list")
                done()
            note("ListA")
            click("notes:item:0:text")
            keys("End")
            write(" edit")
            done()
            note("ListB")
            click("notes:item:0:text")
            keys("Control+z", 3)
            time.sleep(1)
            done()
            got = by("ListB")
            ok("notes: Ctrl+Z in a row of another list", [[i[1] for i in n["items"]] for n in got] == [["ListB row"]], got)

            add("BoxFirst", "BoxFirstText")
            click("notes:new-text")
            # Once: in an empty box a second Ctrl+Z takes the wrong words away again.
            keys("Control+z", 1)
            time.sleep(1)
            s.shot(f"{browser}-c605-notes-box")
            click("notes:add")
            got = [n for n in saved() if "BoxFirst" in n["text"]]
            ok("notes: the box for a new note has no words of the last one", len(got) == 1, got)

        # ---- Sheets
        def sheet():
            s.open("sheets")
            s.need(s.wait_for(lambda: s.snapshot("sheets"), secs=60), "a sheet is open")
            time.sleep(2)

        def inside(member, pattern):
            """The saved file, read from the server."""
            time.sleep(5)
            r = s.pg.request.get(f"{s.base}/api/files/{s.snapshot('fileId')}")
            s.need(r.ok, "the file is read", r.status)
            z = zipfile.ZipFile(io.BytesIO(r.body()))
            return re.findall(pattern, " ".join(z.read(n).decode("utf8", "replace") for n in z.namelist() if n.startswith(member)), re.S)

        def panel(name, row, add_rule, at):
            s.hook("selection.set", range=at)
            s.key("alt+slash")
            s.pg.keyboard.type(name, delay=40)
            time.sleep(1)
            click(f"cmdsearch:row:{row}")
            time.sleep(1)
            if add_rule in targets():
                click(add_rule)
                time.sleep(0.6)

        def options():
            return inside("xl/worksheets/sheet1", r"<formula1>(.*?)</formula1>")

        def validation():
            sheet()
            panel("Data validation", 1, "dv:add_rule", "B2:B4")
            click("dv:item:0")
            write("Alpha")
            write("Option")
            keys("Control+z")
            time.sleep(0.4)
            got = options()
            ok("validation control: Ctrl+Z takes back the last words only", len(got) == 1 and "Alpha" in got[0] and "Option" not in got[0], got)
            keys("Control+y")
            time.sleep(STEP)
            got = options()
            ok("validation control: Ctrl+Y brings them back", len(got) == 1 and "AlphaOption" in got[0], got)
            click("dv:done")
            s.hook("selection.set", range="D2:D4")
            time.sleep(1)
            click("dv:add_rule")
            click("dv:item:0")
            keys("Control+z")
            time.sleep(STEP)
            s.shot(f"{browser}-c605-validation")
            click("dv:range")
            got = options()
            ok("validation: a new rule has no words of another rule", len([x for x in got if "Alpha" in x]) == 1, got)

        def colours():
            def contains():
                click("select:cf_condition")
                click("select:cf_condition:Text contains")
            sheet()
            panel("Conditional formatting", 0, "cf:add", "B2:B4")
            contains()
            click("cf:value1")
            write("Alpha")
            write("Rule")
            keys("Control+z")
            keys("Control+y")
            time.sleep(STEP)
            got = inside("xl/worksheets/sheet1", r"<cfRule.*?</cfRule>")
            ok("colour rule control: Ctrl+Z, then Ctrl+Y", len(got) == 1 and "AlphaRule" in got[0], got)
            s.click_text("Done")
            time.sleep(1)
            panel("Conditional formatting", 0, "cf:add", "D2:D4")
            contains()
            click("cf:value1")
            keys("Control+z")
            time.sleep(STEP)
            s.shot(f"{browser}-c605-colours")
            click("cf:range")
            got = inside("xl/worksheets/sheet1", r"<cfRule.*?</cfRule>")
            ok("colour rule: a new rule has no words of another rule", len([x for x in got if "Alpha" in x]) == 1, got)

        def chart():
            sheet()
            s.hook("selection.set", range="B2")
            for v in "12345":
                s.pg.keyboard.type(v)
                s.key("Return", settle=0.3)
            s.hook("selection.set", range="B2:B6")
            s.key("alt+slash")
            s.pg.keyboard.type("Chart", delay=40)
            time.sleep(1)
            s.key("Return")
            time.sleep(2)
            s.click_text("tab:Customise")
            time.sleep(1)
            s.click_text("Chart & axis titles ▾")
            time.sleep(1)
            click("chart:title")
            write("Alpha")
            write("Title")
            keys("Control+z")
            keys("Control+y")
            time.sleep(STEP)
            got = inside("xl/charts/chart", r"<a:t>([^<]*)</a:t>")
            ok("chart control: Ctrl+Z, then Ctrl+Y", got.count("AlphaTitle") == 1, got)
            click("select:chart_title_which")
            click("select:chart_title_which:Horizontal axis title")
            click("chart:title")
            keys("Control+z")
            time.sleep(STEP)
            s.shot(f"{browser}-c605-chart")
            got = inside("xl/charts/chart", r"<a:t>([^<]*)</a:t>")
            ok("chart: another title has no words of the first", len([x for x in got if "Alpha" in x]) == 1, got)

        def photos():
            from PIL import Image
            rq = s.pg.request
            folder = rq.post(f"{s.base}/api/folders?name={quote(s.unique('Undo pics'))}").json()["path"]
            ids = []
            for i, colour in enumerate(("#3155c0", "#c05531")):
                buf = io.BytesIO()
                Image.new("RGB", (300, 180), colour).save(buf, "PNG")
                ids.append(rq.post(f"{s.base}/api/files?folder={quote(folder)}&name=Pic{i + 1}.png&as_is=1", data=buf.getvalue()).json()["id"])
            caption = lambda: [rq.get(f"{s.base}/api/photos/info/{i}").json()["info"]["caption"] for i in ids]  # noqa: E731
            s.open("drive", path=f"/?test&dir={quote(folder)}")
            time.sleep(3)
            click("item:Pic1.png")
            s.key("Return")
            s.need(s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[0], secs=20), "the first picture is open")
            click("viewer:info")
            time.sleep(1)

            def other(key, i):
                s.click_xy(300, 450)
                s.key(key)
                s.need(s.wait_for(lambda: s.snapshot("home.photos.viewer.id") == ids[i], secs=10), f"picture {i + 1} is open")
                time.sleep(1)

            for i, text in enumerate(("AlphaCaption", "BetaCaption")):
                if i:
                    other("Right", 1)
                click("viewer:info:edit:caption")
                write(text)
                click("viewer:info:edit:title")
                time.sleep(2)
            s.need(caption() == ["AlphaCaption", "BetaCaption"], "both captions are typed and saved", caption())
            other("Left", 0)
            click("viewer:info:edit:caption")
            keys("End")
            write(" edit")
            click("viewer:info:edit:title")
            time.sleep(2)
            other("Right", 1)
            click("viewer:info:edit:caption")
            keys("Control+z", 3)
            time.sleep(1)
            s.shot(f"{browser}-c605-photos")
            click("viewer:info:edit:title")
            time.sleep(3)
            print(f"SEEN {tag} photos: captions after Ctrl+Z in the second: {caption()}", flush=True)

        for name, part in {"notes": notes, "validation": validation, "colours": colours, "chart": chart, "photos": photos}.items():
            if only and name not in only:
                continue
            try:
                part()
            except Exception as e:  # one place that stops does not hide the others
                traceback.print_exc()
                if name == "photos":
                    print(f"SEEN {tag} photos: not reached: {e}", flush=True)
                else:
                    ok(f"{name}: reached the end", False, e)
        print(f"SBK browser: {browser}", flush=True)
    return wrong


if __name__ == "__main__":
    args = sys.argv[1:]
    only = args[args.index("--only") + 1].split(",") if "--only" in args else []
    pos = [x for x in args if not x.startswith("--") and x not in (",".join(only),)]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), only)
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
