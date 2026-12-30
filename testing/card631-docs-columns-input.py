#!/usr/bin/env python3
"""Card 631, real mouse and keys: Docs > Format > Columns > More options. The columns are read from the saved file.
 1. A new document in centimetres: nothing to save at first; typed text goes to the window only; three columns with a
    line saved with Enter, there after a reload, one Undo takes them back; Cancel and Escape change nothing.
 2. Narrow left, and widths of one's own: a typed width takes from its neighbour. Text running on fills the wide column.
 3. A selected paragraph gets a part of its own.
 4. A file from Word with five parts: two columns for one part leave the others' as they were; everything selected says
    Mixed, and a line for all of it keeps each part's number and widths.
 5. A low window keeps Cancel and Save. Somebody who views has the row in grey.
Pictures for a look at them (SHOTS, STARBASE_THEME=light|dark), 1200 px wide.
    card631-docs-columns-input.py --testn 38 [--browsers chromium]
"""
import io, os, re, subprocess, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
FILE = "word-columns.docx"


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])
    time.sleep(1)


def cols_of(body):
    """Each part's columns as the file says them, without the ids and in one spelling."""
    x = zipfile.ZipFile(io.BytesIO(body)).read("word/document.xml").decode()
    out = []
    for m in re.finditer(r"<w:cols\b([^>]*?)(/>|>(.*?)</w:cols>)", x, re.S):
        a = dict(re.findall(r'w:(\w+)="([^"]*)"', m[1]))
        own = re.findall(r'<w:col\b[^>]*?w:w="(\d+)"', m[3] or "")
        out.append((int(a.get("num", len(own) or 1)), a.get("sep") in ("1", "true"), [int(w) for w in own]))
    return out


def run(base, testn):
    fails = 0
    theme = os.environ.get("STARBASE_THEME") or "light"
    for br in BROWSERS:
        res = {}
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                win = lambda: s.snapshot("shell.dialogs.columns")
                shut = lambda: s.wait_for(lambda: win() is None, 10)
                shot = lambda name: s.shot(f"{br}-{theme}-{name}")
                api = s.base + "/api/files"

                def press(name):
                    s.wait_for(lambda: f"columns:{name}" in (s.snapshot("targets") or {}), 10)
                    x, y = s._locate(f"columns:{name}"); s.click_xy(x, y); time.sleep(0.4)

                def pick(what, name):
                    press(what); press(f"{what}:{name}")

                def write(field, text):
                    press(field); s.key("ctrl+a"); typ(text)

                def menu():
                    s.click_text("menu:Format"); time.sleep(0.5); s.click_text("Columns"); time.sleep(0.8)

                def show():
                    menu(); s.click_text("More options…")
                    if not s.wait_for(win, 10): raise AssertionError("the window did not open")

                def fid():
                    return re.search(r"file=([^&]+)", s.pg.url)[1]

                def saved(want, secs=30):
                    """Whether the saved file comes to say `want`."""
                    got = []
                    def there():
                        r = s.pg.request.get(f"{api}/{fid()}"); got[:] = [cols_of(r.body())]
                        return got[0] == want
                    ok = bool(s.wait_for(there, secs))
                    if not ok: print(f"  the file says {got}, not {want}", flush=True)
                    return ok

                s.sign_in("ada"); s.pg.set_viewport_size({"width": 1200, "height": 800})
                s.open("docs"); time.sleep(3)
                s.click_xy(600, 420); typ("The garden survey")
                s.hook("text.insert", text=" and what the beds told us about water, light and soil" * 40); time.sleep(1)
                one = [(1, False, [])]
                # 1
                menu(); shot("0-menu"); s.click_text("More options…")
                if not s.wait_for(win, 10): raise AssertionError("the window did not open")
                shot("1-open")
                w = win(); res["nothing to save"] = w["save"] is False and w["count"] == 1 and w["choices"] == ["Whole document"]
                typ("x"); res["typing stays out of the page"] = "x" not in s.snapshot("text")[-3:]
                press("cancel"); shut(); show()
                press("more"); press("more"); press("line"); shot("2-three")
                w = win(); res["three with a line"] = (w["count"], w["line"], w["save"]) == (3, True, True)
                write("space", "2"); res["2 cm"] = abs(win()["space"] - 56.7) < 0.1
                s.key("Return"); res["enter saves"] = bool(shut()); time.sleep(1); shot("3-result")
                three = [(3, True, [])]
                res["in the file"] = saved(three)
                url = s.pg.url; s.pg.goto("about:blank"); s.open("docs", path="/" + url.split("/", 3)[3]); time.sleep(3)
                show(); w = win(); res["there after a reload"] = (w["count"], w["line"]) == (3, True)
                press("fewer"); s.key("Escape"); res["escape closes"] = bool(shut()); time.sleep(3)
                res["and changes nothing"] = saved(three, 5)
                show(); write("count", "1"); press("save"); shut(); res["one again, without the line"] = saved(one)
                s.key("ctrl+z"); res["one undo"] = saved(three)
                # 2
                show(); write("count", "2"); press("options"); pick("widths", "Left"); shot("4-narrow-left")
                a, b = win()["rows"]; res["one third"] = abs(2 * a[0] - b[0]) < 0.5
                pick("widths", "Own"); write("width:1", "6"); shot("5-own")
                a, b = win()["rows"]; room = a[0] + a[1] + b[0]
                res["the neighbour gives"] = abs(a[0] - 170.1) < 0.2 and win()["save"]
                write("width:1", "4"); a, b = win()["rows"]
                res["and takes"] = abs(a[0] + a[1] + b[0] - room) < 0.2 and abs(a[0] - 113.4) < 0.2
                press("save"); shut(); time.sleep(1); shot("6-own-result")
                # The text fills the wide column, and a click at the end of a line there lands there.
                s.click_xy(860, 420); typ("QQ"); shot("6b-typed-in-the-wide-column")
                at = s.snapshot("text").find("QQ"); print(f"  typed at {at}", flush=True)
                res["a click in the wide column"] = at > 600
                s.wait_for(lambda: len(cols_of(s.pg.request.get(f"{api}/{fid()}").body())[0][2]) == 2, 30)
                n, line, own = cols_of(s.pg.request.get(f"{api}/{fid()}").body())[0]
                res["own widths in the file"] = n == 2 and line and len(own) == 2 and abs(own[0] - 2268) <= 2
                # 3
                s.open("docs"); time.sleep(3)
                s.click_xy(600, 420); typ("First part"); s.key("Return"); typ("The part with columns"); s.key("Return"); typ("Last part")
                s.key("Up"); s.key("Home"); s.key("shift+End")
                show(); res["selected text first"] = win()["choices"][0] == "Selected text only" and win()["to"] == "Selected"
                press("to"); shot("7-apply-to"); press("to:Selected"); press("more"); press("save"); shut()
                res["a part of its own"] = saved([(1, False, []), (2, False, []), (1, False, [])])
                # 4
                r = s.pg.request.post(f"{api}?folder=&name=columns-{br}-{theme}-{int(time.time())}.docx&as_is=1", data=open(os.path.join(os.path.dirname(os.path.abspath(__file__)), FILE), "rb").read())
                s.open("docs", path=f"/docs/?file={r.json()['id']}&test"); time.sleep(4)
                was = cols_of(s.pg.request.get(f"{api}/{fid()}").body())
                res["the file's own"] = [c[0] for c in was] == [1, 3, 2, 20, 2]
                s.click_xy(600, 300); s.key("ctrl+Home"); show()
                res["this part only"] = win()["choices"][0].startswith("Only page")
                press("more"); shot("8-file"); press("save"); shut()
                now = [(2, False, []), *was[1:]]
                res["the others stay"] = saved(now)
                s.key("ctrl+a"); show(); shot("9-mixed")
                w = win(); res["mixed"] = w["count"] is None and w["line"] is None
                press("cancel"); shut(); s.key("ctrl+Home"); show(); pick("to", "Whole"); press("line"); shot("10-line-for-all")
                w = win(); print(f"  for all: {w}", flush=True)
                press("cancel"); shut(); res["cancel changes nothing"] = saved(now, 5)
                # 5
                s.key("ctrl+Home"); s.pg.set_viewport_size({"width": 1200, "height": 420}); time.sleep(2)
                show()
                if not win()["more"]: press("options")
                shot("11-low")
                y = lambda n: s.snapshot("targets")[f"columns:{n}"][1]
                res["low window"] = y("save") < 400 and y("cancel") < 400
                press("cancel"); shut(); s.pg.set_viewport_size({"width": 1200, "height": 800}); time.sleep(2)
                s.hook("view.viewing", value=True); time.sleep(0.8)
                menu(); shot("12-viewer")
                if s.wait_for(lambda: "More options…" in (s.snapshot("targets") or {}), 2): s.click_text("More options…")
                time.sleep(1); res["grey for a viewer"] = win() is None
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
        file = open(os.path.join(HERE, "../stardocs/app/src/testdata", FILE), "rb").read()
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docscolumns631", pyname="docs_columns_input.py", shots_to=out, extra={FILE: file},
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(base, testn) else 0)
