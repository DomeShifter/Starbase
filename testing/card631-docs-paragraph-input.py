#!/usr/bin/env python3
"""Card 631, real mouse and keys: Docs > Format > Line and paragraph spacing > Paragraph. The paragraphs are read from the
saved file.
 1. A new document in centimetres: nothing to save at first; typed text goes to the window only; indents, a hanging first
    line and exact spacing saved with Enter, there after a reload, one Undo takes them back; Escape changes nothing.
 2. More and Tab stops: a page of one's own; the button is grey while something is unsaved.
 3. Two paragraphs that differ say Mixed and keep what is not touched.
 4. A low window keeps its buttons. Somebody who views has the row in grey.
Pictures for a look at them (SHOTS, STARBASE_THEME=light|dark), 1200 px wide.
    card631-docs-paragraph-input.py --testn 38 [--browsers chromium]
"""
import io, os, re, subprocess, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])
    time.sleep(1)


def paras_of(body):
    """Each paragraph's own indents, spacing, alignment and page break, as the file says them."""
    x = zipfile.ZipFile(io.BytesIO(body)).read("word/document.xml").decode()
    out = []
    for m in re.finditer(r"<w:p\b[^>]*?(?:/>|>(.*?)</w:p>)", x, re.S):
        p = {}
        props = re.search(r"<w:pPr>(.*?)</w:pPr>", m[1] or "", re.S)
        for tag, attrs in re.findall(r"<w:(ind|spacing|jc|pageBreakBefore)\b([^>]*)", props[1] if props else ""):
            p.update({f"{tag}.{k}": v for k, v in re.findall(r'w:(\w+)="([^"]*)"', attrs)} or {tag: "on"})
        out.append(p)
    return out


def run(base, testn):
    fails = 0
    theme = os.environ.get("STARBASE_THEME") or "light"
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                win = lambda: s.snapshot("shell.dialogs.paragraph")
                shut = lambda: s.wait_for(lambda: win() is None, 10)
                shot = lambda name: s.shot(f"{br}-{theme}-{name}")
                api = s.base + "/api/files"

                def press(name):
                    s.wait_for(lambda: f"paragraph:{name}" in (s.snapshot("targets") or {}), 10)
                    x, y = s._locate(f"paragraph:{name}"); s.click_xy(x, y); time.sleep(0.4)

                def pick(what, name):
                    press(what); press(f"{what}:{name}")

                def write(field, text):
                    press(field); s.key("ctrl+a"); typ(text)

                def menu():
                    s.click_text("menu:Format"); time.sleep(0.5); s.click_text("Line and paragraph spacing"); time.sleep(0.8)

                def show():
                    menu(); s.click_text("Paragraph…")
                    if not s.wait_for(win, 10): raise AssertionError("the window did not open")

                def fid():
                    return re.search(r"file=([^&]+)", s.pg.url)[1]

                def saved(i, want, secs=30):
                    """Whether paragraph `i` of the saved file comes to have `want`; None = not there."""
                    got = []
                    def there():
                        got[:] = paras_of(s.pg.request.get(f"{api}/{fid()}").body())
                        return len(got) > i and all(got[i].get(k) == v for k, v in want.items())
                    ok = bool(s.wait_for(there, secs))
                    if not ok: print(f"  the file says {got}, not {want} for {i}", flush=True)
                    return ok

                s.sign_in("ada"); s.pg.set_viewport_size({"width": 1200, "height": 800})
                s.open("docs"); time.sleep(3)
                s.click_xy(600, 420); typ("The garden survey")
                s.hook("text.insert", text=" and what the beds told us about water, light and soil" * 12); time.sleep(1)
                # 1
                menu(); shot("p0-menu"); s.click_text("Paragraph…")
                if not s.wait_for(win, 10): raise AssertionError("the window did not open")
                time.sleep(0.5); shot("p1-open")
                w = win(); res["nothing to save"] = w["save"] is False and w["align"] == "Left" and w["left"] == "0 cm"
                typ("x"); res["typing stays out of the page"] = "x" not in s.snapshot("text")[-3:]
                press("cancel"); shut(); show()
                pick("align", "Justify"); press("first"); shot("p2-first-line"); press("first:Hanging")
                res["room to hang in"] = win()["left"] == "1.27 cm"
                pick("line", "Exactly"); write("value", "20"); write("before", "12"); shot("p3-filled")
                s.key("Return"); res["enter saves"] = bool(shut()); time.sleep(1); shot("p4-result")
                mine = {"jc.val": "both", "ind.left": "720", "ind.hanging": "720", "spacing.line": "400", "spacing.lineRule": "exact", "spacing.before": "240"}
                res["in the file"] = saved(0, mine)
                url = s.pg.url; s.pg.goto("about:blank"); s.open("docs", path="/" + url.split("/", 3)[3]); time.sleep(3)
                show(); w = win(); res["there after a reload"] = (w["line"], w["value"], w["first"], w["save"]) == ("Exactly", "20 pt", "Hanging", False)
                write("after", "9"); s.key("Escape"); res["escape closes"] = bool(shut()); time.sleep(3)
                res["and changes nothing"] = saved(0, mine, 5)
                show(); write("before", "3"); press("save"); shut(); res["one field"] = saved(0, {**mine, "spacing.before": "60"})
                s.key("ctrl+z"); res["one undo"] = saved(0, mine)
                # 2
                show(); press("more"); time.sleep(0.4); shot("p5-more")
                press("contextualSpacing"); press("tabs"); res["tab stops wait"] = win() is not None
                time.sleep(1.2); shot("p6-tabs-grey"); press("contextualSpacing"); press("tabs")
                res["tab stops open"] = bool(shut()); time.sleep(0.6); shot("p7-tabs")
                typ("9"); s.key("Escape"); time.sleep(0.5); res["and take the keys"] = "9" not in s.snapshot("text")
                show(); press("more"); press("pageBreakBefore"); press("save"); shut(); res["a new page"] = saved(0, {**mine, "pageBreakBefore": "on"})
                # 3
                s.key("ctrl+End"); s.key("Return"); typ("Another one"); show()
                pick("align", "Center"); pick("first", "None"); pick("line", "Single"); press("save"); shut()
                res["the second"] = saved(1, {"jc.val": "center"})
                s.key("ctrl+a"); show(); shot("p8-mixed"); w = win()
                res["mixed"] = w["align"] is None and w["line"] is None and w["first"] is None and w["save"] is False
                write("after", "9"); press("save"); shut()
                res["only the space after"] = saved(0, {**mine, "spacing.after": "180"}) and saved(1, {"jc.val": "center", "spacing.after": "180"})
                # 4
                s.key("ctrl+Home"); s.pg.set_viewport_size({"width": 1200, "height": 600}); time.sleep(2)
                show(); press("more"); time.sleep(0.4); shot("p9-low")
                y = lambda n: s.snapshot("targets")[f"paragraph:{n}"][1]
                res["low window"] = y("save") < 590 and y("cancel") < 590 and y("tabs") < 590
                press("cancel"); shut(); s.pg.set_viewport_size({"width": 1200, "height": 800}); time.sleep(2)
                s.hook("view.viewing", value=True); time.sleep(0.8)
                s.click_text("menu:Format"); time.sleep(0.8); shot("p10-viewer")
                for row in ("Line and paragraph spacing", "Paragraph…"):
                    if s.wait_for(lambda: row in (s.snapshot("targets") or {}), 2): s.click_text(row)
                    time.sleep(0.6)
                res["grey for a viewer"] = win() is None
                s.key("Escape"); s.key("Escape")
        except Exception as e:
            res["no error"] = False; print(f"  [{br} {theme}] {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br} {theme}] {res}", flush=True)
        fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s631"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsparagraph631", pyname="docs_paragraph_input.py", shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(base, testn) else 0)
