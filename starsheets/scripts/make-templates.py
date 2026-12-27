#!/usr/bin/env python3
"""Writes the starter templates (crates/templates/files/*) as small, plain Office files.

Original content only. Run from anywhere: python3 starsheets/scripts/make-templates.py
The output is deterministic (fixed zip dates), so re-running changes nothing unless this does.
"""
import os
import re
import zipfile
from xml.sax.saxutils import escape

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "templates", "files")
XML = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
PKG = "http://schemas.openxmlformats.org/package/2006/relationships"
CT = "http://schemas.openxmlformats.org/package/2006/content-types"
RELS_CT = '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/>'


def write(name, parts):
    with zipfile.ZipFile(os.path.join(OUT, name), "w", zipfile.ZIP_DEFLATED) as z:
        for path, text in parts:
            info = zipfile.ZipInfo(path, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, XML + text)


def rels(items):
    body = "".join(f'<Relationship Id="rId{i + 1}" Type="{t}" Target="{tg}"/>' for i, (t, tg) in enumerate(items))
    return f'<Relationships xmlns="{PKG}">{body}</Relationships>'


# ------------------------------------------------------------------ documents

W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"


def para(text, size=22, bold=False, before=0, after=120, colour=None):
    rpr = ("<w:b/>" if bold else "") + (f'<w:color w:val="{colour}"/>' if colour else "") + f'<w:sz w:val="{size}"/>'
    run = f'<w:r><w:rPr>{rpr}</w:rPr><w:t xml:space="preserve">{escape(text)}</w:t></w:r>' if text else ""
    return f'<w:p><w:pPr><w:spacing w:before="{before}" w:after="{after}"/></w:pPr>{run}</w:p>'


def title(t):
    return para(t, size=40, bold=True, after=80)


def heading(t):
    return para(t, size=28, bold=True, before=240, after=80, colour="1F4E79")


# The styles of a new document in Docs (card 499): Roboto 11 for the text and the headings, as
# `docs_look` in stardocs/app/src/shell.rs gives its own (card 143). Printed by Docs' own writer:
# the ignored test `print_the_styles` in stardocs/app/src/new_file_tests.rs.
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "docs-styles.xml"), encoding="utf-8") as f:
    STYLES = f.read().strip()
BRITISH = '<w:lang w:val="en-GB"'
assert STYLES.count(BRITISH) == 1


def page(width, height, margin, header):
    """The paper, in twentieths of a point."""
    return (f'<w:sectPr><w:pgSz w:w="{width}" w:h="{height}"/><w:pgMar w:top="{margin}" w:right="{margin}" w:bottom="{margin}" '
            f'w:left="{margin}" w:header="{header}" w:footer="{header}" w:gutter="0"/></w:sectPr>')


A4 = page(11906, 16838, 1134, 567)  # 2 cm margins
LETTER = page(12240, 15840, 1440, 720)  # 1 inch margins


def docx(name, paras, us_page=A4):
    """`<name>.docx` for British English and `<name>-us.docx` for American: same words, another language."""
    docx_in(f"{name}.docx", paras, STYLES, A4)
    docx_in(f"{name}-us.docx", paras, STYLES.replace(BRITISH, '<w:lang w:val="en-US"'), us_page)


def docx_in(name, paras, styles, sect, footer=None):
    """`footer`: what stands at the foot of every page."""
    if footer is not None:
        return with_footer(name, paras, styles, sect, footer)
    body = "".join(paras)
    write(name, [
        ("[Content_Types].xml", f'<Types xmlns="{CT}">{RELS_CT}<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>'),
        ("_rels/.rels", rels([(f"{REL}/officeDocument", "word/document.xml")])),
        ("word/_rels/document.xml.rels", rels([(f"{REL}/styles", "styles.xml")])),
        ("word/styles.xml", styles),
        ("word/document.xml", f'<w:document xmlns:w="{W}"><w:body>{body}{sect}</w:body></w:document>'),
    ])


docx("cv", [
    title("Your Name"),
    para("Town, Country  ·  you@example.com  ·  01234 567890", colour="595959"),
    heading("Profile"),
    para("Two or three sentences about who you are, what you are good at and the kind of work you are looking for."),
    heading("Experience"),
    para("Job title, Organisation", bold=True, after=40),
    para("Month Year – Present", colour="595959", after=60),
    para("What you were responsible for, and one result you are proud of, with a number if you can."),
    para("Job title, Organisation", bold=True, after=40),
    para("Month Year – Month Year", colour="595959", after=60),
    para("What you did there and what changed because of it."),
    heading("Education"),
    para("Qualification, Place of study", bold=True, after=40),
    para("Year – Year", colour="595959"),
    heading("Skills"),
    para("Skill one  ·  Skill two  ·  Skill three  ·  Languages"),
])

docx("letter", [
    para("Your Name"),
    para("Your street, Town, Postcode", after=360),
    para("Their Name"),
    para("Their organisation"),
    para("Their street, Town, Postcode", after=360),
    para("1 January 2026", after=360),
    para("Dear Their Name,"),
    para("Subject of the letter", bold=True),
    para("Say why you are writing in the first sentence. Keep each paragraph to one point."),
    para("Give the details they need: dates, amounts, reference numbers."),
    para("End with what you would like them to do next, and by when.", after=360),
    para("Yours sincerely,", after=720),
    para("Your Name"),
])

docx("meeting-notes", [
    title("Meeting notes"),
    para("Date: 1 January 2026   ·   Time: 10:00   ·   Place: room or video link", colour="595959"),
    para("Attendees: Name, Name, Name", colour="595959"),
    heading("Agenda"),
    para("1. First topic"),
    para("2. Second topic"),
    para("3. Any other business"),
    heading("Notes"),
    para("What was discussed and agreed, one short paragraph per topic."),
    heading("Action items"),
    para("☐ Who – what – by when"),
    para("☐ Who – what – by when"),
    heading("Next meeting"),
    para("Date and time"),
])

# The blank document behind "New › Document" (card 293): one empty paragraph. The American one is US
# Letter, as Docs' own new page (card 631).
docx("blank-document", [para("")], us_page=LETTER)

# ---- the report: real headings, a contents list, a table and page numbers

DARK_BLUE, GREY = "1F4E79", "595959"


def with_footer(name, paras, styles, sect, footer):
    doc_ns = f'xmlns:w="{W}" xmlns:r="{REL}"'
    wml = "application/vnd.openxmlformats-officedocument.wordprocessingml"
    sect = sect.replace("<w:sectPr>", '<w:sectPr><w:footerReference w:type="default" r:id="rId2"/>')
    write(name, [
        ("[Content_Types].xml", f'<Types xmlns="{CT}">{RELS_CT}<Override PartName="/word/document.xml" ContentType="{wml}.document.main+xml"/>'
                                f'<Override PartName="/word/styles.xml" ContentType="{wml}.styles+xml"/>'
                                f'<Override PartName="/word/footer1.xml" ContentType="{wml}.footer+xml"/></Types>'),
        ("_rels/.rels", rels([(f"{REL}/officeDocument", "word/document.xml")])),
        ("word/_rels/document.xml.rels", rels([(f"{REL}/styles", "styles.xml"), (f"{REL}/footer", "footer1.xml")])),
        ("word/styles.xml", styles),
        ("word/document.xml", f'<w:document {doc_ns}><w:body>{"".join(paras)}{sect}</w:body></w:document>'),
        ("word/footer1.xml", f'<w:ftr {doc_ns}>{footer}</w:ftr>'),
    ])


def restyled(styles):
    """The look the other templates give their lines by hand (`para`, `title`, `heading`), as styles:
    a heading somebody adds later, and the contents list, then look the same."""
    def look(sid, ppr, rpr):
        nonlocal styles
        start = styles.index(f'w:styleId="{sid}"')
        end = styles.index("</w:style>", start)
        head = re.sub(r"<w:pPr>.*?</w:pPr>|<w:rPr>.*?</w:rPr>", "", styles[start:end])
        styles = styles[:start] + head + (f"<w:pPr>{ppr}</w:pPr>" if ppr else "") + (f"<w:rPr>{rpr}</w:rPr>" if rpr else "") + styles[end:]

    def spaced(before, after):
        return f'<w:spacing w:before="{before}" w:after="{after}"/>'

    look("Normal", spaced(0, 120), "")
    look("Title", spaced(0, 80), '<w:b/><w:sz w:val="40"/>')
    look("Subtitle", spaced(0, 120), f'<w:color w:val="{GREY}"/><w:sz w:val="28"/>')
    for level, (before, size) in enumerate([(240, 28), (200, 24), (160, 22)]):
        look(f"Heading{level + 1}", f'<w:keepNext/><w:keepLines/>{spaced(before, 80)}<w:outlineLvl w:val="{level}"/>',
             f'<w:b/><w:color w:val="{DARK_BLUE}"/><w:sz w:val="{size}"/>')
    look("Caption", f"<w:keepNext/>{spaced(120, 80)}", f'<w:color w:val="{GREY}"/><w:sz w:val="20"/>')
    return styles


def styled(style, text, ppr=""):
    return f'<w:p><w:pPr><w:pStyle w:val="{style}"/>{ppr}</w:pPr><w:r><w:t xml:space="preserve">{escape(text)}</w:t></w:r></w:p>'


def field(instr, result):
    return ('<w:r><w:fldChar w:fldCharType="begin"/></w:r>'
            f'<w:r><w:instrText xml:space="preserve"> {escape(instr)} </w:instrText></w:r>'
            '<w:r><w:fldChar w:fldCharType="separate"/></w:r>'
            f'<w:r><w:t>{result}</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>')


# (level, words); all of them stand on the page after the contents list. Docs' own test
# (`the_reports_contents_list_is_right_as_it_opens`) holds the list and its page numbers to what Docs makes of it.
SECTIONS = [(1, "Summary"), (1, "Introduction"), (1, "Findings"), (2, "First finding"), (2, "Second finding"), (1, "Conclusions"), (1, "References")]
HEADINGS_PAGE = 2


def section(i):
    level, words = SECTIONS[i]
    first = "<w:pageBreakBefore/>" if i == 0 else ""
    return (f'<w:p><w:pPr><w:pStyle w:val="Heading{level}"/>{first}</w:pPr><w:bookmarkStart w:id="{i}" w:name="_Toc{i + 1:09}"/>'
            f'<w:r><w:t>{words}</w:t></w:r><w:bookmarkEnd w:id="{i}"/></w:p>')


def contents(width):
    """Word's own contents list, as its References tab makes one, with its entries filled in."""
    begin = ('<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> TOC \\o "1-3" \\h \\z \\u </w:instrText></w:r>'
             '<w:r><w:fldChar w:fldCharType="separate"/></w:r>')
    out = [styled("TOCHeading", "Contents")]
    for i, (level, words) in enumerate(SECTIONS):
        mark = f"_Toc{i + 1:09}"
        out.append(f'<w:p><w:pPr><w:pStyle w:val="TOC{level}"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="{width - 10}"/></w:tabs></w:pPr>'
                   f'{begin if i == 0 else ""}<w:hyperlink w:anchor="{mark}" w:history="1"><w:r><w:t>{words}</w:t></w:r><w:r><w:tab/></w:r>'
                   f'{field(f"PAGEREF {mark} " + chr(92) + "h", HEADINGS_PAGE)}</w:hyperlink>'
                   f'{"<w:r><w:fldChar w:fldCharType=" + chr(34) + "end" + chr(34) + "/></w:r>" if i == len(SECTIONS) - 1 else ""}</w:p>')
    return ('<w:sdt><w:sdtPr><w:docPartObj><w:docPartGallery w:val="Table of Contents"/><w:docPartUnique/></w:docPartObj></w:sdtPr>'
            f'<w:sdtContent>{"".join(out)}</w:sdtContent></w:sdt>')


def table(rows, widths):
    edges = "".join(f'<w:{e} w:val="single" w:sz="4" w:space="0" w:color="BFBFBF"/>' for e in ["top", "left", "bottom", "right", "insideH", "insideV"])
    out = []
    for r, row in enumerate(rows):
        cells = []
        for text, w in zip(row, widths):
            shade = '<w:shd w:val="clear" w:color="auto" w:fill="DEEAF6"/>' if r == 0 else ""
            bold = "<w:rPr><w:b/></w:rPr>" if r == 0 else ""
            cells.append(f'<w:tc><w:tcPr><w:tcW w:w="{w}" w:type="dxa"/>{shade}</w:tcPr><w:p><w:pPr><w:spacing w:before="60" w:after="60"/></w:pPr>'
                         f'<w:r>{bold}<w:t>{escape(text)}</w:t></w:r></w:p></w:tc>')
        head = "<w:trPr><w:cantSplit/><w:tblHeader/></w:trPr>" if r == 0 else "<w:trPr><w:cantSplit/></w:trPr>"
        out.append(f'<w:tr>{head}{"".join(cells)}</w:tr>')
    grid = "".join(f'<w:gridCol w:w="{w}"/>' for w in widths)
    return (f'<w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="{sum(widths)}" w:type="dxa"/><w:tblBorders>{edges}</w:tblBorders>'
            f'<w:tblLayout w:type="fixed"/></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{"".join(out)}</w:tbl>')


def report(width):
    """`width`: the text's, in twentieths of a point."""
    third = width * 3 // 10
    return [
        styled("Title", "Report title"),
        styled("Subtitle", "What the report is about, in one line"),
        para("Your Name  ·  1 January 2026", after=360, colour=GREY),
        contents(width),
        section(0),
        styled("Normal", "Write this part last. In three or four sentences, say what the report is about, what you found and what you recommend. "
                         "Some people will read only this."),
        section(1),
        styled("Normal", "Say why the report was written, who asked for it and which question it answers."),
        styled("Normal", "Then say what you looked at, what you left out, and where your information comes from."),
        section(2),
        styled("Normal", "Give each finding its own heading, the most important one first. A small table helps when there is something to compare."),
        f'<w:p><w:pPr><w:pStyle w:val="Caption"/></w:pPr><w:r><w:t xml:space="preserve">Table </w:t></w:r>'
        f'{field("SEQ Table " + chr(92) + "* ARABIC", 1)}<w:r><w:t>: What the table shows</w:t></w:r></w:p>',
        table([["What you compared", "Result", "Source"], ["First item", "Number or short answer", "Where it comes from"],
               ["Second item", "Number or short answer", "Where it comes from"]], [third, third, width - 2 * third]),
        section(3),
        styled("Normal", "Say what you found in one sentence. Then give the facts behind it: figures, dates, or what people told you."),
        section(4),
        styled("Normal", "Do the same here, and say how it fits with the first."),
        section(5),
        styled("Normal", "Answer the question from the introduction, and say how sure you are."),
        styled("Normal", "End with what should happen next, who should do it, and by when."),
        section(6),
        styled("Normal", "List every source you used, so that a reader can find it."),
        styled("Normal", "Author (year). Title. Publisher or web address."),
        styled("Normal", "Author (year). Title. Publisher or web address."),
    ]


PAGE_NUMBER = f'<w:p><w:pPr><w:pStyle w:val="Footer"/><w:jc w:val="center"/></w:pPr>{field("PAGE", 1)}</w:p>'
docx_in("report.docx", report(9638), restyled(STYLES), A4, PAGE_NUMBER)
docx_in("report-us.docx", report(9360), restyled(STYLES.replace(BRITISH, '<w:lang w:val="en-US"')), LETTER, PAGE_NUMBER)

# ------------------------------------------------------------------ spreadsheets

S = "http://schemas.openxmlformats.org/spreadsheetml/2006/main"


def xlsx(name, sheet, rows, widths, freeze=True):
    strings, index = [], {}

    def sid(t):
        if t not in index:
            index[t] = len(strings)
            strings.append(t)
        return index[t]

    xml_rows = []
    for r, row in enumerate(rows, start=1):
        cells = []
        for c, v in enumerate(row):
            ref = f"{chr(ord('A') + c)}{r}"
            bold = r == 1 or (isinstance(v, tuple) and v[0] == "b")
            if isinstance(v, tuple):
                v = v[1]
            s = ' s="1"' if bold else ""
            if v is None:
                continue
            if isinstance(v, str) and v.startswith("="):
                cells.append(f'<c r="{ref}"{s}><f>{escape(v[1:])}</f></c>')
            elif isinstance(v, (int, float)):
                cells.append(f'<c r="{ref}"{s}><v>{v}</v></c>')
            else:
                cells.append(f'<c r="{ref}"{s} t="s"><v>{sid(v)}</v></c>')
        xml_rows.append(f'<row r="{r}">{"".join(cells)}</row>')
    cols = "".join(f'<col min="{i + 1}" max="{i + 1}" width="{w}" customWidth="1"/>' for i, w in enumerate(widths))
    cols = f"<cols>{cols}</cols>" if cols else ""
    pane = '<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>' if freeze else ""
    sst = "".join(f"<si><t>{escape(t)}</t></si>" for t in strings)
    sml = "application/vnd.openxmlformats-officedocument.spreadsheetml"
    styles = (f'<styleSheet xmlns="{S}"><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font>'
              '<font><b/><sz val="11"/><name val="Calibri"/></font></fonts>'
              '<fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills>'
              '<borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders>'
              '<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>'
              '<cellXfs count="2"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>'
              '<xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/></cellXfs></styleSheet>')
    write(name, [
        ("[Content_Types].xml", f'<Types xmlns="{CT}">{RELS_CT}'
                                f'<Override PartName="/xl/workbook.xml" ContentType="{sml}.sheet.main+xml"/>'
                                f'<Override PartName="/xl/worksheets/sheet1.xml" ContentType="{sml}.worksheet+xml"/>'
                                f'<Override PartName="/xl/styles.xml" ContentType="{sml}.styles+xml"/>'
                                f'<Override PartName="/xl/sharedStrings.xml" ContentType="{sml}.sharedStrings+xml"/></Types>'),
        ("_rels/.rels", rels([(f"{REL}/officeDocument", "xl/workbook.xml")])),
        ("xl/workbook.xml", f'<workbook xmlns="{S}" xmlns:r="{REL}"><sheets><sheet name="{escape(sheet)}" sheetId="1" r:id="rId1"/></sheets></workbook>'),
        ("xl/_rels/workbook.xml.rels", rels([(f"{REL}/worksheet", "worksheets/sheet1.xml"), (f"{REL}/styles", "styles.xml"), (f"{REL}/sharedStrings", "sharedStrings.xml")])),
        ("xl/worksheets/sheet1.xml", f'<worksheet xmlns="{S}"><sheetViews><sheetView workbookViewId="0">{pane}</sheetView></sheetViews>'
                                     f'{cols}<sheetData>{"".join(xml_rows)}</sheetData></worksheet>'),
        ("xl/styles.xml", styles),
        ("xl/sharedStrings.xml", f'<sst xmlns="{S}" count="{len(strings)}" uniqueCount="{len(strings)}">{sst}</sst>'),
    ])


budget = [["Item", "Planned", "Actual", "Difference"], [("b", "Income")]]
for item, plan in [("Pay", 2000), ("Other income", 0)]:
    r = len(budget) + 1
    budget.append([item, plan, plan, f"=C{r}-B{r}"])
inc_end = len(budget)
budget.append([("b", "Total income"), f"=SUM(B3:B{inc_end})", f"=SUM(C3:C{inc_end})", f"=C{inc_end + 1}-B{inc_end + 1}"])
inc_total = len(budget)
budget.append([("b", "Spending")])
first = len(budget) + 1
for item, plan in [("Rent or mortgage", 800), ("Bills", 200), ("Food", 300), ("Travel", 120),
                   ("Phone and internet", 50), ("Savings", 200), ("Fun", 100), ("Other", 50)]:
    r = len(budget) + 1
    budget.append([item, plan, 0, f"=B{r}-C{r}"])
last = len(budget)
budget.append([("b", "Total spending"), f"=SUM(B{first}:B{last})", f"=SUM(C{first}:C{last})", f"=B{last + 1}-C{last + 1}"])
spend_total = len(budget)
budget.append([])
budget.append([("b", "Left over"), f"=B{inc_total}-B{spend_total}", f"=C{inc_total}-C{spend_total}"])
xlsx("monthly-budget.xlsx", "Budget", budget, [24, 12, 12, 12])

todo = [["Task", "Who", "Due", "Status", "Notes"]]
for t, s in [("First task", "Not started"), ("Second task", "In progress"), ("Third task", "Done")]:
    todo.append([t, "Name", "2026-01-31", s])
end = len(todo)
todo.append([])
todo.append([("b", "Done"), f'=COUNTIF(D2:D{end},"Done")&" of "&COUNTA(A2:A{end})'])
xlsx("todo-tracker.xlsx", "To-do", todo, [32, 14, 12, 14, 32])

# The blank spreadsheet behind "New › Spreadsheet" (card 293).
xlsx("blank-spreadsheet.xlsx", "Sheet1", [], [], freeze=False)

# ------------------------------------------------------------------ presentation

A = "http://schemas.openxmlformats.org/drawingml/2006/main"
P = "http://schemas.openxmlformats.org/presentationml/2006/main"
NS = f'xmlns:a="{A}" xmlns:r="{REL}" xmlns:p="{P}"'
EMPTY_TREE = '<p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree>'


def box(i, x, y, w, h, lines, size, bold=False, colour="202124"):
    b = ' b="1"' if bold else ""
    paras = "".join(f'<a:p><a:r><a:rPr lang="en-GB" sz="{size}"{b}><a:solidFill><a:srgbClr val="{colour}"/></a:solidFill></a:rPr>'
                    f'<a:t>{escape(t)}</a:t></a:r></a:p>' for t in lines)
    return (f'<p:sp><p:nvSpPr><p:cNvPr id="{i}" name="Text {i}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>'
            f'<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>'
            f'<p:txBody><a:bodyPr wrap="square"/><a:lstStyle/>{paras}</p:txBody></p:sp>')


def slide(shapes):
    tree = EMPTY_TREE.replace("</p:spTree>", "".join(shapes) + "</p:spTree>")
    return f'<p:sld {NS}><p:cSld>{tree}</p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>'


CX, CY = 12192000, 6858000
slides = [
    slide([box(2, 914400, 2286000, 10363200, 1143000, ["Presentation title"], 4400, True),
           box(3, 914400, 3505200, 10363200, 685800, ["Your name  ·  Date"], 2000, colour="5F6368")]),
    slide([box(2, 609600, 457200, 10972800, 914400, ["Why this matters"], 3200, True),
           box(3, 609600, 1524000, 10972800, 4572000, ["• The problem in one line", "• Who it affects", "• What happens if nothing changes"], 2400)]),
    slide([box(2, 609600, 457200, 10972800, 914400, ["What we propose"], 3200, True),
           box(3, 609600, 1524000, 10972800, 4572000, ["• The idea", "• What it costs", "• When it can be ready"], 2400)]),
    slide([box(2, 914400, 2743200, 10363200, 1143000, ["Questions?"], 4400, True)]),
]
solid = '<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>'
theme = (f'<a:theme xmlns:a="{A}" name="Plain"><a:themeElements><a:clrScheme name="Plain">'
         '<a:dk1><a:srgbClr val="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>'
         '<a:dk2><a:srgbClr val="202124"/></a:dk2><a:lt2><a:srgbClr val="F1F3F4"/></a:lt2>'
         '<a:accent1><a:srgbClr val="1A73E8"/></a:accent1><a:accent2><a:srgbClr val="34A853"/></a:accent2>'
         '<a:accent3><a:srgbClr val="FBBC04"/></a:accent3><a:accent4><a:srgbClr val="EA4335"/></a:accent4>'
         '<a:accent5><a:srgbClr val="5F6368"/></a:accent5><a:accent6><a:srgbClr val="9334E6"/></a:accent6>'
         '<a:hlink><a:srgbClr val="1A73E8"/></a:hlink><a:folHlink><a:srgbClr val="9334E6"/></a:folHlink></a:clrScheme>'
         '<a:fontScheme name="Plain"><a:majorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>'
         '<a:minorFont><a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme>'
         '<a:fmtScheme name="Plain"><a:fillStyleLst>' + solid * 3 + '</a:fillStyleLst>'
         '<a:lnStyleLst>' + f'<a:ln w="9525">{solid}</a:ln>' * 3 + '</a:lnStyleLst>'
         '<a:effectStyleLst>' + '<a:effectStyle><a:effectLst/></a:effectStyle>' * 3 + '</a:effectStyleLst>'
         '<a:bgFillStyleLst>' + solid * 3 + '</a:bgFillStyleLst></a:fmtScheme>'
         '</a:themeElements></a:theme>')
master = (f'<p:sldMaster {NS}><p:cSld>{EMPTY_TREE}</p:cSld>'
          '<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" '
          'accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>'
          '<p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>')
layout = (f'<p:sldLayout {NS} type="blank" preserve="1"><p:cSld name="Blank">{EMPTY_TREE}</p:cSld>'
          '<p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>')

def deck(name, slides):
    n = len(slides)
    pres = (f'<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst>'
            '<p:sldIdLst>' + "".join(f'<p:sldId id="{256 + i}" r:id="rId{i + 3}"/>' for i in range(n)) + '</p:sldIdLst>'
            f'<p:sldSz cx="{CX}" cy="{CY}"/><p:notesSz cx="{CY}" cy="{CX}"/></p:presentation>')
    pml = "application/vnd.openxmlformats-officedocument.presentationml"
    overrides = (f'<Override PartName="/ppt/presentation.xml" ContentType="{pml}.presentation.main+xml"/>'
                 f'<Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{pml}.slideMaster+xml"/>'
                 f'<Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="{pml}.slideLayout+xml"/>'
                 '<Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>'
                 + "".join(f'<Override PartName="/ppt/slides/slide{i + 1}.xml" ContentType="{pml}.slide+xml"/>' for i in range(n)))
    to_layout = rels([(f"{REL}/slideLayout", "../slideLayouts/slideLayout1.xml")])
    parts = [
        ("[Content_Types].xml", f'<Types xmlns="{CT}">{RELS_CT}{overrides}</Types>'),
        ("_rels/.rels", rels([(f"{REL}/officeDocument", "ppt/presentation.xml")])),
        ("ppt/presentation.xml", pres),
        ("ppt/_rels/presentation.xml.rels", rels([(f"{REL}/slideMaster", "slideMasters/slideMaster1.xml"), (f"{REL}/theme", "theme/theme1.xml")]
                                                 + [(f"{REL}/slide", f"slides/slide{i + 1}.xml") for i in range(n)])),
        ("ppt/slideMasters/slideMaster1.xml", master),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels([(f"{REL}/slideLayout", "../slideLayouts/slideLayout1.xml"), (f"{REL}/theme", "../theme/theme1.xml")])),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels([(f"{REL}/slideMaster", "../slideMasters/slideMaster1.xml")])),
        ("ppt/theme/theme1.xml", theme),
    ]
    for i, s in enumerate(slides):
        parts.append((f"ppt/slides/slide{i + 1}.xml", s))
        parts.append((f"ppt/slides/_rels/slide{i + 1}.xml.rels", to_layout))
    write(name, parts)


deck("plain-deck.pptx", slides)
# The blank deck behind "New › Presentation" (card 293): one empty slide.
deck("blank-deck.pptx", [slide([])])
print("wrote", sorted(os.listdir(OUT)))
