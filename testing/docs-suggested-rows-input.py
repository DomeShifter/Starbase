#!/usr/bin/env python3
"""Real input: table rows added or deleted as a suggestion, in Word (first part) and in Docs (second part).
ada uploads a .docx written here with the markup Word uses (the mark in w:trPr, and marks on the text and
the end of each cell), opens it, types one word below the table and waits until it is saved.
  typed   : in the saved file every row has the marks it came with, and the new word is there.
  settled : real clicks on the cards: accept an added row and reject a deleted one (both stay, without marks),
            reject an added row and accept a deleted one (both go). The saved file says the same.
  undone  : Ctrl+Z for each click. The saved word/document.xml is the one from before the clicks.
  covered : an added row whose words are not marked: the whole row selected, then Accept. It stays, without its mark.
Second part, a table without marks. ada is suggesting: Tab in the last cell and a word in the new row, and a row deleted.
  marked  : both rows are marked in the saved file, the others are as they were.
  Add row, Delete row : a click on such a row shows its card; a mouse click on each of its two buttons, saved, then Ctrl+Z.
  reopened: the same cards after opening the file again.
  bob     : he may edit, and deletes ada's row while suggesting: it stays with both marks. He refuses that himself: only
            ada's mark is left. Then he deletes it once more and leaves it at that.
  two     : ada's page, open since before that, saves a deleted row: her version becomes a "(conflicted copy)", and the
            document is as bob left it.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run). Missing data FAILS.
The saved files are left beside the pictures."""
import io, json, os, re, secrets, subprocess, sys, time, zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
Q = "{" + W + "}"
DATES = {"Ana": "2026-03-01T10:00:00Z", "Bo": "2026-03-02T11:30:00Z"}
ROWS = [("", "Plant", "Count"), ("+Ana", "Fern", "3"), ("-Bo", "Moss", "7"), ("+Ana", "", ""),
        ("", "Ivy", "9"), ("+Bo", "Sage", "5"), ("-Ana", "Reed", "4"), ("+Ana*", "Mint", "6"),
        ("", "Total", "28")]  # *: only the row is marked, the text in its cells is not
CLICKS = [("Fern", "accept"), ("Moss", "reject"), ("Sage", "reject"), ("Reed", "accept")]
PLAIN = [("", "Kind", "Count"), ("", "Fern", "3"), ("", "Ivy", "9")]
KIND = {"+": "ins", "-": "del"}


def the_file(table=ROWS):
    ids = iter(range(100, 1000))

    def mark(m, inside=None):
        if not m:
            return inside or ""
        el, who = KIND[m[0]], m[1:]
        start = f'<w:{el} w:id="{next(ids)}" w:author="{who}" w:date="{DATES[who]}"'
        return start + "/>" if inside is None else f"{start}>{inside}</w:{el}>"

    def para(m, text):
        t = "delText" if m.startswith("-") else "t"
        run = mark(m, f'<w:r><w:{t} xml:space="preserve">{text}</w:{t}></w:r>') if text else ""
        return f"<w:p><w:pPr><w:rPr>{mark(m)}</w:rPr></w:pPr>{run}</w:p>"

    def row(m, *cells):
        inner, m = "" if m.endswith("*") else m, m.rstrip("*")
        tcs = "".join(f'<w:tc><w:tcPr><w:tcW w:w="3000" w:type="dxa"/></w:tcPr>{para(inner, c)}</w:tc>' for c in cells)
        return f"<w:tr><w:trPr>{mark(m)}</w:trPr>{tcs}</w:tr>"

    side = "".join(f'<w:{x} w:val="single" w:sz="4" w:space="0" w:color="auto"/>' for x in ("top", "left", "bottom", "right", "insideH", "insideV"))
    body = (para("", "Before.") + f'<w:tbl><w:tblPr><w:tblW w:w="6000" w:type="dxa"/><w:tblBorders>{side}</w:tblBorders></w:tblPr>'
            '<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>' + "".join(row(*r) for r in table) + "</w:tbl>" + para("", "After."))
    head = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
    pk = "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    parts = {
        "[Content_Types].xml": f'{head}<Types xmlns="{pk}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
        "_rels/.rels": f'{head}<Relationships xmlns="{pk}/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'{head}<w:document xmlns:w="{W}"><w:body>{body}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, xml in parts.items():
            z.writestr(name, xml)
    return out.getvalue()


def document(b):
    return zipfile.ZipFile(io.BytesIO(b)).read("word/document.xml").decode()


def rows(b):
    """Every row: its marks, and for each cell its words with the marks on them, and the marks on its end."""
    def marks(el):
        return [(x.tag[len(Q):], x.get(Q + "author"), x.get(Q + "date")) for x in (el if el is not None else []) if x.tag in (Q + "ins", Q + "del")]

    def runs(p):
        out = []

        def walk(el, on):
            for x in el:
                if x.tag in (Q + "ins", Q + "del"):
                    walk(x, on + [(x.tag[len(Q):], x.get(Q + "author"), x.get(Q + "date"))])
                elif x.tag == Q + "r":
                    out.append(("".join(t.text or "" for t in x if t.tag in (Q + "t", Q + "delText")), on))
        walk(p, [])
        return out
    return [(marks(r.find(Q + "trPr")), [(runs(p), marks(p.find(f"{Q}pPr/{Q}rPr"))) for p in r.iter(Q + "p")])
            for r in ET.fromstring(document(b)).iter(Q + "tr")]


def words(b):
    return re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", document(b))


def by_words(b):
    """The rows of a file by the words in them: who marked the row, and how."""
    return {"".join(t for cell in c for t, _ in cell[0]): [(k, who.split(" (")[0].lower()) for k, who, _ in m] for m, c in rows(b)}


def made_here(s, br, shots):
    """The second part (see above)."""
    res, name, headers = {}, f"here-{secrets.token_hex(3)}", {"content-type": "application/json"}
    r = s.ctx.request.post(f"{s.base}/api/files?folder=ada&name={name}.docx", data=the_file(PLAIN))
    assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
    fid = r.json()["id"]
    r = s.ctx.request.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "edit"}}), headers=headers)
    assert r.status < 400, f"shared {r.status} {r.text()[:120]}"

    def stored(step):
        r = s.ctx.request.get(f"{s.base}/api/files/{fid}")
        assert r.status == 200, f"{step}: download {r.status}"
        with open(os.path.join(shots, f"{br}-{step}.docx"), "wb") as f:
            f.write(r.body())
        return r.body()

    def saved(step):
        time.sleep(1.5)
        assert s.wait_for(lambda: s.snapshot("shell.saved") == "saved" and not s.snapshot("dirty"), secs=40), f"{step}: not saved"
        return stored(step)

    def opened():
        s.open("docs", path=f"/docs/?file={fid}&test")
        assert s.wait_for(lambda: "After." in (s.snapshot("text") or ""), secs=40), "not opened"
        time.sleep(2)

    def click_cell(row, col=0):
        pos = {"story": "body", "path": [1, row, col, 0], "off": 0}
        s.hook("select.range", anchor=pos, focus=pos)
        time.sleep(0.6)
        c = s.snapshot("caret")
        assert c, "no caret in the hook state"
        s.click_xy(c["x"] + 2, c["y"] + c["h"] / 2)
        time.sleep(1.0)
        return s.snapshot("suggestionCard")

    def press(card, button):
        assert card and card["buttons"], f"no card with buttons: {card}"
        x, y, w, h = card[button]
        s.click_xy(x + w / 2, y + h / 2)
        time.sleep(1.2)

    opened()
    s.hook("review.trackChanges", value=True)
    click_cell(2, 1)
    s.key("Tab", settle=0.6)
    empty = click_cell(3)
    res["an empty new row has a card"] = bool(empty) and empty["line"] == "Add row"
    subprocess.run(["xdotool", "type", "--delay", "60", "Moss"], check=True)
    click_cell(1)
    s.hook("table.deleteRow")
    marked = saved("marked")
    old = {"KindCount": [], "Fern3": [("del", "ada")], "Ivy9": [], "Moss": [("ins", "ada")]}
    print("  marked rows", by_words(marked), flush=True)
    res["marked: the new and the deleted row, no other"] = by_words(marked) == old
    for row, line, on, off in ((3, "Add row: Moss", {"Moss": []}, "Moss"), (1, "Delete row: Fern 3", "Fern3", {"Fern3": []})):
        for button, want in (("accept", on), ("reject", off)):
            card = click_cell(row)
            print(f"  card in row {row}: {card}", flush=True)
            s.shot(f"{br}-7-{line[:3]}-{button}")
            press(card, button)
            got = by_words(saved(f"{line[:3]}-{button}"))
            left = {**old, **want} if isinstance(want, dict) else {k: v for k, v in old.items() if k != want}
            res[f"{line}: {button}"] = card["line"] == line and got == left
            s.key("ctrl+z", settle=1.0)
    back = saved("back")
    res["each click undone in one step"] = document(back) == document(marked)

    first = s.pg
    s.pg = s.ctx.new_page()
    opened()
    res["reopened: the same cards"] = [(click_cell(r) or {}).get("line") for r in (1, 3)] == ["Delete row: Fern 3", "Add row: Moss"]
    s.pg.close()

    bobs = first.context.browser.new_context(viewport={"width": 1280, "height": 800})
    r = bobs.request.post(f"{s.base}/api/login", data=json.dumps({"username": "bob", "password": "bobspassword"}), headers=headers)
    assert r.status == 200, f"bob signs in: {r.status}"
    s.pg = bobs.new_page()
    s.pg.bring_to_front()
    opened()
    s.hook("review.trackChanges", value=True)
    click_cell(3)
    s.hook("table.deleteRow")
    both = by_words(saved("bob"))
    print("  after bob", both, flush=True)
    res["bob: ada's row has both marks"] = both == {**old, "Moss": [("ins", "ada"), ("del", "bob")]}
    press(click_cell(3), "reject")
    res["bob: refused, only ada's mark is left"] = by_words(saved("bob-refused")) == old
    # A lasting change, only a mark: it must not get lost when ada's older page saves.
    click_cell(3)
    s.hook("table.deleteRow")
    last = saved("bob-again")
    res["bob: his mark is there again"] = by_words(last) == both

    s.pg.close()
    s.pg = first
    s.pg.bring_to_front()
    click_cell(2)
    s.hook("table.deleteRow")
    files = lambda: sorted(f["name"] for f in s.ctx.request.get(f"{s.base}/api/files").json()["files"] if name in f["name"])  # noqa: E731
    s.wait_for(lambda: len(files()) > 1, secs=40)
    sh = s.snapshot("shell") or {}
    print("  files", files(), "| her page", {k: sh.get(k) for k in ("saved", "notice", "page")}, "dirty", s.snapshot("dirty"), "| document", by_words(stored("two")), flush=True)
    s.shot(f"{br}-8-two")
    res["two: ada's later save is a copy, the document as bob left it"] = len(files()) == 2 and stored("two") == last
    copy = next((f["id"] for f in s.ctx.request.get(f"{s.base}/api/files").json()["files"] if name in f["name"] and f["id"] != fid), None)
    res["two: her deleted row is in the copy"] = bool(copy) and by_words(s.ctx.request.get(f"{s.base}/api/files/{copy}").body()) == {**old, "Ivy9": [("del", "ada")]}
    return res


def run(br, base):
    res = {}
    try:
        with Session(br, testn=None, base=base, outdir="shots", theme="light") as s:
            s.sign_in("ada")
            shots = os.environ.get("SBK_SHOTS") or "shots"
            os.makedirs(shots, exist_ok=True)
            first = the_file()
            r = s.ctx.request.post(f"{s.base}/api/files?folder=&name=rows-{secrets.token_hex(3)}.docx&as_is=1", data=first)
            assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
            fid = r.json()["id"]

            def saved(name):
                time.sleep(1.5)
                assert s.wait_for(lambda: s.snapshot("shell.saved") == "saved" and not s.snapshot("dirty"), secs=40), f"{name}: not saved"
                r = s.ctx.request.get(f"{s.base}/api/files/{fid}")
                assert r.status == 200, f"{name}: download {r.status}"
                with open(os.path.join(shots, f"{br}-{name}.docx"), "wb") as f:
                    f.write(r.body())
                return r.body()

            sugg = lambda: s.hook("review.trackedSuggestions") or []  # noqa: E731
            res["the upload is kept as it was sent"] = s.ctx.request.get(f"{s.base}/api/files/{fid}").body() == first
            s.open("docs", path=f"/docs/?file={fid}&test")
            assert s.wait_for(lambda: "After." in (s.snapshot("text") or ""), secs=40), "not opened"
            time.sleep(2)
            groups = sugg()
            for g in groups:
                print("  suggestion", {k: g.get(k) for k in ("kind", "old", "new", "author", "start")}, flush=True)
            s.shot(f"{br}-1-open")

            def click_at(pos):
                s.hook("select.range", anchor=pos, focus=pos)
                time.sleep(0.6)
                c = s.snapshot("caret")
                assert c, "no caret in the hook state"
                s.click_xy(c["x"] + 2, c["y"] + c["h"] / 2)
                time.sleep(1.0)

            # One word below the table, by keyboard.
            click_at({"block": 2, "off": 6})
            s.key("End", settle=0.4)
            subprocess.run(["xdotool", "type", "--delay", "60", " Typed"], check=True)
            typed = saved("typed")
            res["typed: the word is in the file"] = "".join(words(typed)).endswith("After. Typed")
            res["typed: every row as it came"] = len(rows(first)) == len(ROWS) and rows(typed) == rows(first)
            s.shot(f"{br}-2-typed")

            clicks = 0
            for word, how in CLICKS:
                for n in range(4):  # a row may have more than one card
                    g = next((g for g in sugg() if word in (g.get("old") or "") + (g.get("new") or "")), None)
                    if not g:
                        break
                    pos = dict(g["start"])
                    pos["off"] = pos.get("off", 0) + 1
                    click_at(pos)
                    c = s.snapshot("suggestionCard")
                    print(f"  card at {word}: {c}", flush=True)
                    assert c and c["buttons"], f"no card with buttons at {word}"
                    s.shot(f"{br}-3-card-{word}")
                    x, y, w, h = c[how]
                    s.click_xy(x + w / 2, y + h / 2)
                    time.sleep(1.2)
                    clicks += 1
                res[f"{word}: a card to {how}"] = n > 0
            s.shot(f"{br}-4-settled")
            settled = saved("settled")
            got = {"".join(t for cell in c for t, _ in cell[0]): (m, c) for m, c in rows(settled)}
            bare = lambda k: k in got and got[k][0] == [] and all(e == [] and all(on == [] for _, on in r) for r, e in got[k][1])  # noqa: E731
            print("  settled rows", [(k, v[0]) for k, v in got.items()], flush=True)
            res["settled: Fern and Moss stay without marks"] = bare("Fern3") and bare("Moss7")
            res["settled: Sage and Reed are gone"] = "Sage5" not in got and "Reed4" not in got and len(rows(settled)) == len(ROWS) - 2
            res["settled: the empty row keeps its mark"] = "" in got and got[""][0] == [("ins", "Ana", DATES["Ana"])]

            for _ in range(clicks):
                s.key("ctrl+z", settle=1.0)
            undone = saved("undone")
            s.shot(f"{br}-5-undone")
            print(f"  {clicks} clicks undone; suggestions {len(groups)} at first, {len(sugg())} now", flush=True)
            res["undone: every row as it came"] = rows(undone) == rows(first)
            res["undone: word/document.xml as before the clicks"] = document(undone) == document(typed) != document(settled)

            at = next(i for i, x in enumerate(ROWS) if x[1] == "Mint")
            s.hook("select.range", anchor={"story": "body", "path": [1, at, 0, 0], "off": 0},
                   focus={"story": "body", "path": [1, at, 1, 0], "off": 1})
            time.sleep(0.6)
            s.hook("review.accept")
            covered, want = rows(saved("covered")), rows(first)
            res["covered: Mint came with a mark on the row only"] = want[at][0] != [] and all(e == [] and all(on == [] for _, on in r) for r, e in want[at][1])
            want[at] = ([], want[at][1])
            res["covered: Mint stays without its mark, the other rows as they were"] = covered == want
            s.shot(f"{br}-6-covered")
            res.update(made_here(s, br, shots))
    except Exception as e:
        res["error"] = False
        print(f"  [{br}] {type(e).__name__}: {str(e)[:400]}", flush=True)
    ok = len(res) == 27 and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {len(res)} checks {res}", flush=True)
    return ok


if __name__ == "__main__":
    args = [x for x in sys.argv[1:] if not x.startswith("--")]
    sys.exit(0 if run(args[0] if args else os.environ.get("SBK_BROWSER", "chromium"), os.environ.get("SBK_BASE")) else 1)
