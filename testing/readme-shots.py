#!/usr/bin/env python3
"""README screenshots (card 131): demo files + shots at 1280x800 into docs/images/.

    python3 -I testing/readme-shots.py --testn 21        # from the worktree; runs on CT105 via starbase_ui

Seed photos first: python3 -I testing/seed.py --url <ready URL> --password adapassword --set gps (and --set shapes).
Makes demo files for the generic account ada (Budget.xlsx, Newsletter.docx, Launch.pptx, Launch plan.kanban,
Ideas.notes) with openpyxl / python-docx / python-pptx (pip --target ./lib on CT105), uploads them with as_is=1,
then shoots: hero (Drive home, nothing open), drive, sheets, docs, slides, kanban, notes (light), photos (dark).
Afterwards: pngquant/oxipng each PNG (<300 KB), LOOK at every one for names/IPs/hostnames before committing.
"""
import json, os, subprocess, sys, time

TOOLS = os.path.expanduser("~/.claude/tools")
sys.path.insert(0, TOOLS) if not os.path.exists("starbase_ui.py") else None
sys.path.insert(0, os.path.join(os.getcwd(), "lib"))
import starbase_ui
from starbase_ui import Session

NAMES = {"xlsx": "Budget.xlsx", "docx": "Newsletter.docx", "pptx": "Launch.pptx",
         "kanban": "Launch plan.kanban", "notes": "Ideas.notes"}


def make_files(d):
    from openpyxl import Workbook
    from openpyxl.chart import BarChart, Reference
    from openpyxl.formatting.rule import CellIsRule
    from openpyxl.styles import Font, PatternFill
    from openpyxl.worksheet.datavalidation import DataValidation
    wb = Workbook(); ws = wb.active; ws.title = "Budget"
    ws.append(["Category", "Planned", "Actual", "Difference", "Status"])
    rows = [("Rent", 950, 950), ("Food", 320, 356), ("Transport", 120, 98), ("Energy", 140, 151),
            ("Phone and internet", 45, 45), ("Savings", 300, 300), ("Fun", 150, 182), ("Gifts", 60, 25)]
    for i, (c, p, a) in enumerate(rows, start=2):
        ws.append([c, p, a, f"=B{i}-C{i}", "Done" if a <= p else "Check"])
    n = len(rows) + 1
    ws.append(["Total", f"=SUM(B2:B{n})", f"=SUM(C2:C{n})", f"=B{n+1}-C{n+1}", ""])
    for c in ws[1] + ws[n + 1]: c.font = Font(bold=True)
    for row in ws.iter_rows():
        for c in row: c.font = Font(bold=c.font.bold, size=14)
    for col in "ABCDE": ws.column_dimensions[col].width = 18
    ws.column_dimensions["A"].width = 26
    ws.conditional_formatting.add(f"D2:D{n}", CellIsRule(operator="lessThan", formula=["0"], fill=PatternFill("solid", fgColor="F4C7C3")))
    dv = DataValidation(type="list", formula1='"Done,Check,Later"'); ws.add_data_validation(dv); dv.add(f"E2:E{n}")
    ch = BarChart(); ch.title = "Planned and actual"; ch.add_data(Reference(ws, min_col=2, max_col=3, min_row=1, max_row=n), titles_from_data=True)
    ch.set_categories(Reference(ws, min_col=1, min_row=2, max_row=n)); ws.add_chart(ch, "G2")
    wb.save(f"{d}/{NAMES['xlsx']}")

    import docx
    doc = docx.Document(); doc.add_heading("Community garden newsletter", 0)
    doc.add_paragraph("Spring is here, and the beds are ready for planting. Here is what is coming up this month.")
    doc.add_heading("This month", 1)
    for t in ("Seed swap on Saturday morning", "New compost bins by the gate", "Watering rota starts on the 1st"):
        doc.add_paragraph(t, style="List Bullet")
    doc.add_heading("Who looks after what", 1)
    tb = doc.add_table(rows=1, cols=2); tb.style = "Light Grid Accent 1"
    tb.rows[0].cells[0].text, tb.rows[0].cells[1].text = "Bed", "Looked after by"
    for a, b in (("Herbs", "Ada"), ("Beans", "Bob"), ("Flowers", "Everyone")):
        r = tb.add_row().cells; r[0].text, r[1].text = a, b
    doc.save(f"{d}/{NAMES['docx']}")

    from pptx import Presentation
    pr = Presentation(); s = pr.slides.add_slide(pr.slide_layouts[0])
    s.shapes.title.text = "Spring launch"; s.placeholders[1].text = "Plan, timeline and next steps"
    s = pr.slides.add_slide(pr.slide_layouts[1]); s.shapes.title.text = "Timeline"
    s.placeholders[1].text = "March: design\nApril: build\nMay: launch"
    pr.save(f"{d}/{NAMES['pptx']}")

    card = lambda t, label="", due="", items=(): {"title": t, "description": "", "label": label, "due": due, "checklist": [[False, x] for x in items]}
    board = {"numbering": False, "last_number": 0, "archive": [], "columns": [
        {"name": "To do", "limit": None, "cards": [card("Write the welcome email", "Writing"), card("Order flyers", "Print", "2026-12-12")]},
        {"name": "In progress", "limit": 3, "colour": [255, 224, 178], "cards": [card("New website page", "Web", items=("Text", "Pictures", "Check links"))]},
        {"name": "Done", "limit": None, "colour": [200, 230, 201], "cards": [card("Pick a date"), card("Book the hall")]}]}
    open(f"{d}/{NAMES['kanban']}", "w").write(json.dumps(board))
    note = lambda i, t, text="", items=(), colour=None, pinned=False: {"id": f"n{i}", "title": t, "text": text, "items": [[False, x] for x in items],
                                                                     **({"colour": colour} if colour else {}), "pinned": pinned, "state": "active", "labels": []}
    book = {"format": 1, "labels": ["Home", "Garden"], "notes": [
        note(1, "Shopping", items=("Bread", "Tomatoes", "Coffee"), colour="amber", pinned=True),
        note(2, "Book ideas", "A story told by a lighthouse keeper.", colour="blue"),
        note(3, "Garden", items=("Sow beans", "Fix the gate"), colour="sage"),
        note(4, "Call back", "Ask about the Saturday seed swap.", colour="pink")]}
    open(f"{d}/{NAMES['notes']}", "w").write(json.dumps(book))


def remote(testn):
    os.makedirs("lib", exist_ok=True); make_files(".")
    out = "readme"
    with Session("chromium", testn=testn, outdir=out, theme="light") as s:
        s.sign_in("ada"); s.open("drive")
        ids = {}
        for k, n in NAMES.items():
            r = s.pg.request.post(f"{s.base}/api/files?folder=ada&name={n}&as_is=1", data=open(n, "rb").read())
            ids[k] = r.json().get("id")
        print("uploaded", ids)
        s.open("drive"); time.sleep(3); s.pg.mouse.move(1100, 700); time.sleep(1); s.shot("drive")
        s.pg.mouse.move(1100, 700); time.sleep(1); s.shot("hero")
        s.open("drive", path=f"/?file={ids['xlsx']}&test"); time.sleep(4); s.shot("sheets")
        s.open("docs", path=f"/docs/?file={ids['docx']}&test"); time.sleep(4); s.shot("docs")
        s.open("slides", path=f"/slides/?file={ids['pptx']}&test"); time.sleep(4); s.key("Escape"); s.pg.mouse.click(640, 400); time.sleep(8); s.shot("slides")
        s.open("drive", path=f"/?board={ids['kanban']}&test"); time.sleep(4); s.shot("kanban")
        s.open("drive", path=f"/?notes={ids['notes']}&test"); time.sleep(4); s.shot("notes")
    with Session("chromium", testn=testn, outdir=out, theme="dark") as s:
        s.sign_in("ada"); import glob
        seen = {}
        for f in sorted(glob.glob("photos/*.jpg")):
            nm = os.path.basename(f)[3:-4]; seen[nm] = seen.get(nm, 0) + 1
            nm = nm if seen[nm] == 1 else f"{nm} {seen[nm]}"
            s.pg.request.post(f"{s.base}/api/files?folder=ada&name={nm}.jpg&as_is=1", data=open(f, "rb").read())
        s.open("drive", tab="photos"); s.hook("home:photos:enable"); time.sleep(4); time.sleep(12); s.pg.mouse.move(1100, 30); time.sleep(1.5); s.shot("photos")


if __name__ == "__main__":
    a = sys.argv[1:]
    testn = a[a.index("--testn") + 1] if "--testn" in a else "21"
    if "--remote" in a:
        remote(testn)
    else:
        starbase_ui.ct("mkdir -p /root/rm131-shots && /opt/pw/bin/pip install -q --target /root/rm131-shots/lib openpyxl python-docx python-pptx")
        rc = starbase_ui.ship_and_run(__file__, ["--testn", testn], rd="/root/rm131-shots", pyname="shots.py",
                                      shots_to=os.path.expanduser("~/.cache/starbase-shots/rm131"), shots_dir="readme")
        sys.exit(rc)
