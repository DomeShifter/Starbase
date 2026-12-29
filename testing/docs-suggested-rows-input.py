#!/usr/bin/env python3
"""Real input: table rows that Word marked as added or deleted keep their marks in Docs.
ada uploads a .docx written here with the markup Word uses (the mark in w:trPr, and marks on the text and
the end of each cell), opens it, types one word below the table and waits until it is saved.
  typed   : in the saved file every row has the marks it came with, and the new word is there.
  settled : real clicks on the cards: accept an added row and reject a deleted one (both stay, without marks),
            reject an added row and accept a deleted one (both go). The saved file says the same.
  undone  : Ctrl+Z for each click. The saved word/document.xml is the one from before the clicks.
  covered : an added row whose words are not marked: the whole row selected, then Accept. It stays, without its mark.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run). Missing data FAILS.
The saved files are left beside the pictures."""
import io, os, re, secrets, subprocess, sys, time, zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
Q = "{" + W + "}"
DATES = {"Ana": "2026-03-01T10:00:00Z", "Bo": "2026-03-02T11:30:00Z"}
ROWS = [("", "Plant", "Count"), ("+Ana", "Fern", "3"), ("-Bo", "Moss", "7"), ("+Ana", "", ""),
        ("", "Ivy", "9"), ("+Bo", "Sage", "5"), ("-Ana", "Reed", "4"), ("+Ana*", "Mint", "6"),
        ("", "Total", "28")]  # *: only the row is marked, the text in its cells is not
CLICKS = [("Fern", "accept"), ("Moss", "reject"), ("Sage", "reject"), ("Reed", "accept")]
KIND = {"+": "ins", "-": "del"}


def the_file():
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
            '<w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>' + "".join(row(*r) for r in ROWS) + "</w:tbl>" + para("", "After."))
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
    except Exception as e:
        res["error"] = False
        print(f"  [{br}] {type(e).__name__}: {str(e)[:400]}", flush=True)
    ok = len(res) == 14 and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {len(res)} checks {res}", flush=True)
    return ok


if __name__ == "__main__":
    args = [x for x in sys.argv[1:] if not x.startswith("--")]
    sys.exit(0 if run(args[0] if args else os.environ.get("SBK_BROWSER", "chromium"), os.environ.get("SBK_BASE")) else 1)
