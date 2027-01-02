#!/usr/bin/env python3
"""Card 497 real input: a table change that can't be a suggestion is refused while Suggesting is on, with a message and a button to Editing.
ada owns a file with a 3x3 table, bob may edit it. Real clicks, drags and keys; what was saved is read from the downloaded file.
menu    bob, suggesting: Format > Table > Insert column right. A message, the table is the same, and Ctrl+Z takes back the word typed before it.
        Three times more Ctrl+Z: nothing left to take back, Suggesting is still on and the next word is a suggestion.
merge   two cells chosen with the mouse, right click > Merge cells. A message, the table is the same.
border  a column's border is dragged: a message, the same widths. A row's border: the row gets higher, as a suggestion.
rows    a word, a new row and a deleted row are suggestions as before, without a message.
switch  the message's button turns Editing on; then the column comes. ada, who is editing, is never refused.
SBK_BASE / SBK_BROWSER come from the browser kit; arguments name the parts.
"""
import io, json, os, re, secrets, subprocess, sys, time, zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
Q = "{" + W + "}"
SAID = "This table change can't be a suggestion. Switch to Editing to make it."
WORDS = (("alpha", "bravo", "charlie"), ("delta", "echo", "foxtrot"), ("golf", "hotel", "india"))
LINES = "".join(f'<w:{e} w:val="single" w:sz="4" w:space="0" w:color="000000"/>' for e in ("top", "left", "bottom", "right", "insideH", "insideV"))
CELL = '<w:tc><w:tcPr><w:tcW w:w="2400" w:type="dxa"/></w:tcPr><w:p><w:r><w:t>{}</w:t></w:r></w:p></w:tc>'
TABLE = (
    f'<w:p><w:r><w:t>above</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w="7200" w:type="dxa"/><w:tblBorders>{LINES}</w:tblBorders><w:tblLayout w:type="fixed"/></w:tblPr>'
    + "<w:tblGrid>" + '<w:gridCol w:w="2400"/>' * 3 + "</w:tblGrid>"
    + "".join("<w:tr>" + "".join(CELL.format(c) for c in r) + "</w:tr>" for r in WORDS)
    + "</w:tbl><w:p><w:r><w:t>below</w:t></w:r></w:p>"
)


def docx(body):
    head, pk = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    parts = {
        "[Content_Types].xml": f'{head}<Types xmlns="{pk}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
        "_rels/.rels": f'{head}<Relationships xmlns="{pk}/relationships"><Relationship Id="rId1" Type="{rel}" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'{head}<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, xml in parts.items():
            z.writestr(name, xml)
    return out.getvalue()


def tree(b):
    return ET.fromstring(zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml"))


def grid(b):
    """What a refused change may not touch: the columns, and each row's cells with their merges and widths."""
    t = tree(b).find(f".//{Q}tbl")
    num = lambda e: round(float(e.get(Q + "w"))) if e is not None else None  # noqa: E731
    cell = lambda c: (num(c.find(f"{Q}tcPr/{Q}tcW")), c.find(f"{Q}tcPr/{Q}gridSpan") is not None, c.find(f"{Q}tcPr/{Q}vMerge") is not None)  # noqa: E731
    return [num(g) for g in t.iter(Q + "gridCol")], [[cell(c) for c in r.iter(Q + "tc")] for r in t.iter(Q + "tr")]


def rows(b):
    """Of each row: its words, whether it is a suggested new or deleted row, and its height."""
    out = []
    for r in tree(b).iter(Q + "tr"):
        pr = r.find(Q + "trPr")
        has = lambda n: pr is not None and pr.find(Q + n) is not None  # noqa: E731
        high = pr.find(Q + "trHeight") if pr is not None else None
        words = "".join(t.text or "" for t in r.iter() if t.tag in (Q + "t", Q + "delText"))
        out.append((words, has("ins"), has("del"), float(high.get(Q + "val")) if high is not None else 0.0))
    return out


class Table:
    """One file of ada's in Drive, that bob may edit, and what a person does with it."""

    def __init__(self, s, name):
        self.s = s
        s.sign_in("ada")
        r = s.ctx.request.post(f"{s.base}/api/files?folder=ada&name={name}-{secrets.token_hex(3)}.docx&as_is=1", data=docx(TABLE))
        assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
        self.id = r.json()["id"]
        r = s.ctx.request.post(f"{s.base}/api/files/{self.id}/sharing", headers={"content-type": "application/json"}, data=json.dumps({"people": {"bob": "edit"}}))
        assert r.status < 400, f"sharing {r.status} {r.text()[:120]}"

    def open(self, who):
        self.s.sign_in(who)
        self.s.open("docs", path=f"/docs/?file={self.id}&test")
        assert self.s.wait_for(lambda: self.s.snapshot("shell.pageRects") and self.s.snapshot("shell.mode"), secs=60), "not opened"
        time.sleep(2)

    def suggesting(self, on):
        self.s.hook("review.trackChanges", value=on)
        want = "suggesting" if on else "editing"
        assert self.s.wait_for(lambda: self.s.snapshot("shell.mode") == want, secs=10), f"mode {self.s.snapshot('shell.mode')}, not {want}"

    def saved(self):
        time.sleep(1.5)
        assert self.s.wait_for(lambda: self.s.snapshot("shell.saved") == "saved" and not self.s.snapshot("dirty"), secs=40), "not saved"
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.id}")
        assert r.status == 200, f"download {r.status}"
        return r.body()

    def spot(self, word):
        """Where the end of `word` is on the screen."""
        self.s.hook("select.text", text=word)
        time.sleep(0.5)
        c = self.s.snapshot("caret")
        assert c, f"no caret at {word}"
        return c["x"] - 4, c["y"] + c["h"] / 2

    def into(self, word):
        self.s.click_xy(*self.spot(word))

    def table_menu(self, item):
        for t in ("menu:Format", "Table", item):
            self.s.click_text(t)
        time.sleep(1)

    def bar(self):
        b = self.s.snapshot("bar") or {}
        return b.get("text"), b.get("action")

    def drag(self, start, end):
        self.s._at(*start)
        subprocess.run(["xdotool", "mousedown", "1"], check=True)
        for i in range(1, 9):
            dx, dy = (end[0] - start[0]) / 8, (end[1] - start[1]) / 8
            subprocess.run(["xdotool", "mousemove_relative", "--", str(round(dx * i) - round(dx * (i - 1))), str(round(dy * i) - round(dy * (i - 1)))], check=True)
            time.sleep(0.08)
        subprocess.run(["xdotool", "mouseup", "1"], check=True)
        time.sleep(1.2)

    def border(self, points, cursor):
        """The first of `points` where the pointer turns into the one for dragging a border."""
        for p in points:
            self.s._at(*p)
            if self.s.pg.evaluate("[...document.querySelectorAll('canvas')].map(c => getComputedStyle(c).cursor).join()").find(cursor) >= 0:
                return p
        raise AssertionError(f"no {cursor} pointer between {points[0]} and {points[-1]}")


def menu(s, shot):
    f = Table(s, "c497-menu")
    f.open("bob")
    f.suggesting(True)
    was = f.saved()
    f.into("golf")
    s.key("End", settle=0.4)
    subprocess.run(["xdotool", "type", "--delay", "60", "x"], check=True)
    typed = f.saved()
    f.into("bravo")
    f.table_menu("Insert column right")
    shot("refused")
    res = {"the message and its button": f.bar() == (SAID, "Switch to Editing")}
    after = f.saved()
    res["the table is the same"] = grid(after) == grid(was) and rows(after) == rows(typed) != rows(was)
    s.key("ctrl+z", settle=1.0)
    after = f.saved()
    res["Ctrl+Z takes back the word before it"] = grid(after) == grid(was) and rows(after) == rows(was)
    for _ in range(3):
        s.key("ctrl+z", settle=0.6)
    res["still suggesting"] = s.snapshot("shell.mode") == "suggesting"
    f.into("golf")
    s.key("End", settle=0.4)
    subprocess.run(["xdotool", "type", "--delay", "60", "y"], check=True)
    res["the next word is a suggestion"] = any("".join(t.text or "" for t in i.iter(Q + "t")) == "y" for i in tree(f.saved()).iter(Q + "ins"))
    return res


def merge(s, shot):
    f = Table(s, "c497-merge")
    f.open("bob")
    f.suggesting(True)
    was = f.saved()
    a, b = f.spot("delta"), f.spot("echo")
    f.drag(a, b)
    s.right_click_xy(b[0] - 6, b[1])
    shot("right-click")
    s.click_text("context: Merge Cells")
    time.sleep(1)
    res = {"the message and its button": f.bar() == (SAID, "Switch to Editing")}
    res["the table is the same"] = grid(f.saved()) == grid(was)
    return res


def border(s, shot):
    f = Table(s, "c497-border")
    f.open("bob")
    f.suggesting(True)
    was = f.saved()
    f.into("echo")
    s.key("Home", settle=0.5)
    c = s.snapshot("caret")
    y = c["y"] + c["h"] / 2
    at = f.border([(c["x"] - d, y) for d in range(1, 24, 2)], "col-resize")
    f.drag(at, (at[0] + 60, at[1]))
    shot("column-border")
    res = {"column: the message": f.bar() == (SAID, "Switch to Editing")}
    res["column: the same widths"] = grid(f.saved()) == grid(was)
    f.open("bob")
    f.suggesting(True)
    f.into("echo")
    c = s.snapshot("caret")
    at = f.border([(c["x"] + 20, c["y"] + c["h"] + d) for d in range(-2, 24, 2)], "row-resize")
    f.drag(at, (at[0], at[1] + 50))
    after = f.saved()
    print("  rows", rows(after), flush=True)
    res["row: higher, no message"] = rows(after)[1][3] > rows(was)[1][3] + 300 and f.bar()[0] != SAID
    res["row: the same columns"] = grid(after) == grid(was)
    return res


def rows_part(s, shot):
    f = Table(s, "c497-rows")
    f.open("bob")
    f.suggesting(True)
    was = f.saved()
    f.into("golf")
    s.key("End", settle=0.4)
    subprocess.run(["xdotool", "type", "--delay", "60", "x"], check=True)
    f.into("bravo")
    f.table_menu("Insert row below")
    f.into("foxtrot")
    f.table_menu("Delete row")
    shot("rows")
    after = f.saved()
    got = [r[:3] for r in rows(after)]
    print("  rows", got, flush=True)
    res = {"a new row, a deleted row and a word are suggestions": got == [("alphabravocharlie", False, False), ("", True, False), ("deltaechofoxtrot", False, True), ("golfxhotelindia", False, False)]}
    res["the word is marked"] = any("".join(t.text or "" for t in i.iter(Q + "t")) == "x" for i in tree(after).iter(Q + "ins"))
    res["no message"] = f.bar()[0] != SAID
    res["the same columns"] = grid(after)[0] == grid(was)[0]
    return res


def switch(s, shot):
    f = Table(s, "c497-switch")
    f.open("bob")
    f.suggesting(True)
    f.into("bravo")
    f.table_menu("Insert column right")
    res = {"refused first": f.bar() == (SAID, "Switch to Editing") and len(grid(f.saved())[0]) == 3}
    s.click_text("message-bar:action")
    res["Editing is on"] = bool(s.wait_for(lambda: s.snapshot("shell.mode") == "editing", secs=5))
    res["the message is gone"] = f.bar()[0] != SAID
    f.table_menu("Insert column right")
    res["the column comes, beside the same cell"] = len(grid(f.saved())[0]) == 4 and f.bar()[0] != SAID
    f.open("ada")
    f.suggesting(False)
    f.into("bravo")
    f.table_menu("Delete column")
    res["ada, editing, is not refused"] = len(grid(f.saved())[0]) == 3 and f.bar()[0] != SAID
    return res


PARTS = {"menu": menu, "merge": merge, "border": border, "rows": rows_part, "switch": switch}


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    names = [a for a in sys.argv[1:] if a in PARTS] or list(PARTS)
    print(f"SBK browser: {br}", flush=True)
    bad = 0
    for name in names:
        res = {}
        try:
            with Session(br, testn=None, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                res = PARTS[name](s, lambda n: s.shot(f"{br}-{n}"))
        except Exception as e:
            res["error"] = False
            print(f"  [{br} {name}] {type(e).__name__}: {re.sub(chr(10), ' ', str(e))[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        bad += not ok
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {name}: {res}", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
