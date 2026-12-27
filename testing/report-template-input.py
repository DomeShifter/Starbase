#!/usr/bin/env python3
"""Card 629: the Report template, with real clicks and keys.
Run:  starbase-browser-kit run JOB testing/report-template-input.py     (SBK_BROWSER=firefox for the second browser)
made    : Drive > New document > Report > Create: it opens with its contents list filled in, two pages;
update  : a heading gets another word, Insert > Table of contents > Update: the list has the new word, also in the saved file;
pictures: the report beside the letter and the CV, light and dark page."""
import html, io, os, re, sys, time, traceback, zipfile
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"users": ["ada"]}
WANT = ["Summary", "Introduction", "Findings", "First finding", "Second finding", "Conclusions", "References"]


def until(fn, secs=25):
    end = time.time() + secs
    while time.time() < end:
        got = fn()
        if got: return got
        time.sleep(0.5)
    return None


def contents(docx):
    """The contents list in the file: words and page number of each line."""
    x = zipfile.ZipFile(io.BytesIO(docx)).read("word/document.xml").decode()
    lines = [p for p in re.findall(r"<w:p[ >].*?</w:p>", x, re.S) if re.search(r'<w:pStyle w:val="TOC[1-9]"', p)]
    return [html.unescape(" ".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)<", p))).strip() for p in lines]


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    res, ids = {}, {}

    def case(name, fn):
        try:
            fn(); res[name] = True
        except Exception as e:  # noqa: BLE001
            res[name] = False
            print(f"  [{br}] {name}: line {[f.lineno for f in traceback.extract_tb(e.__traceback__) if f.filename == __file__][-1]}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        print(f"  [{br}] {'ok  ' if res[name] else 'FAIL'} {name}", flush=True)

    def body(s, fid):
        r = s.ctx.request.get(f"{s.base}/api/files/{fid}")
        assert r.status == 200, r.status
        return r.body()

    def show(s, fid, words):
        s.open("docs", path=f"/docs/?file={fid}&test")
        assert until(lambda: words in (s.snapshot("text") or ""), 60), "the document opens"
        time.sleep(1.5)

    with Session(theme="light") as s:
        s.sign_in("ada")

        def made():
            s.open("drive"); time.sleep(3)
            s.click_text("New"); time.sleep(1); s.click_text("New document")
            assert until(lambda: "new:card:Report" in (s.snapshot("targets") or {}), 15), "the card"
            s.click_text("new:card:Report"); time.sleep(0.6)
            s.shot(f"{br}-card")
            name = s.unique("My report")
            s.click_text("new:name"); s.key("ctrl+a", settle=0.2); s.pg.keyboard.type(name, delay=20)
            s.click_text("new:create")
            got = until(lambda: [f for f in s.ctx.request.get(s.base + "/api/files").json()["files"] if f["name"] == name + ".docx"])
            assert got, "it is made"
            ids["report"] = got[0]["id"]
            for p in list(s.ctx.pages):
                if p is not s.pg: p.close()
            assert contents(body(s, ids["report"])) == [w + " 2" for w in WANT], contents(body(s, ids["report"]))
            show(s, ids["report"], "Report title")
            s.shot(f"{br}-open")
        case("made", made)

        def update():
            show(s, ids["report"], "Report title")
            page = s.snapshot("pages")[0]
            s.click_xy(page[0] + page[2] / 2, page[1] + 90)
            s.key("ctrl+End")
            # Up from the last line: two sources, the line above them, References, two lines, then Conclusions.
            for _ in range(6): s.key("Up", settle=0.15)
            s.key("End", settle=0.2)
            s.pg.keyboard.type(" so far", delay=20)
            assert until(lambda: "Conclusions so far" in s.snapshot("text"), 5), "the words went in the heading"
            s.click_text("menu:Insert"); time.sleep(0.6)
            s.click_text("Table of contents"); time.sleep(0.6)
            s.click_text("Update table of contents"); time.sleep(1)
            s.shot(f"{br}-updated")
            want = [w + (" so far" if w == "Conclusions" else "") + " 2" for w in WANT]
            assert until(lambda: contents(body(s, ids["report"])) == want), contents(body(s, ids["report"]))
        case("update", update)

        for key in ("report", "letter", "cv"):
            r = s.ctx.request.post(f"{s.base}/api/templates/{key}?token={s.unique(key)}")
            assert r.status in (200, 201), r.status
            ids["pic-" + key] = r.json()["id"]

    def pictures():
        for look in ("light", "dark"):
            with Session(theme=look) as s:
                s.sign_in("ada"); s.pg.set_viewport_size({"width": 1440, "height": 1300})
                for key, words in (("report", "Report title"), ("letter", "Your street"), ("cv", "Your Name")):
                    show(s, ids["pic-" + key], words)
                    s.shot(f"{br}-{key}-{look}")
                    if key == "report":
                        p = s.snapshot("pages")[0]
                        s.pg.mouse.move(p[0] + p[2] / 2, 700); s.pg.mouse.wheel(0, p[3] + 20); time.sleep(1.5)
                        s.shot(f"{br}-{key}-2-{look}")
    case("pictures", pictures)
    print(f"{'PASS' if all(res.values()) else 'FAIL'} report-template {br} {res}", flush=True)
    sys.exit(0 if all(res.values()) else 1)


main()
