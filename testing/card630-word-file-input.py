#!/usr/bin/env python3
"""Card 630: a Word file with an upright, a wide and an upright part keeps what each part has, in the real app with
real clicks. word-sections.docx (written by hand with Word's markup, not by Word) is put in Drive and opened; everything
is selected and one margin changed in File > Page setup. The saved file is compared with the ORIGINAL, part by part:
size, direction, the other margins, columns, headers, page numbers. Then a reload, one Ctrl+Z, and the wide part alone.
Pictures: SHOTS, STARBASE_THEME=light|dark.
    card630-word-file-input.py --testn 54 [--browsers chromium]
"""
import io, os, sys, time, zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
SEED = "word-sections.docx"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def read(data):
    """Every part's page settings as {name: value}; what Word takes for granted is filled in."""
    out = []
    for s in ET.fromstring(zipfile.ZipFile(io.BytesIO(data)).read("word/document.xml")).iter(W + "sectPr"):
        v = {"start": "nextPage", "direction": "portrait", "place": "top", "columns": "1", "numbers": "decimal", "own first page": s.find(W + "titlePg") is not None}
        for tag, names in {"pgSz": {"w": "width", "h": "height", "orient": "direction"}, "type": {"val": "start"}, "vAlign": {"val": "place"},
                           "pgMar": {k: k for k in ("top", "bottom", "left", "right", "header", "footer", "gutter")},
                           "pgNumType": {"start": "first number", "fmt": "numbers"}, "cols": {"num": "columns", "sep": "line between"}}.items():
            e = s.find(W + tag)
            for k, name in names.items():
                if e is not None and e.get(W + k) is not None: v[name] = e.get(W + k)
        v["headers"] = sorted((e.tag[len(W):], e.get(W + "type")) for e in s if e.tag in (W + "headerReference", W + "footerReference"))
        v["column widths"] = [(c.get(W + "w"), c.get(W + "space") or "0") for c in s.iter(W + "col")]
        out.append(v)
    return out


def differences(a, b):
    out = [f"{len(a)} parts became {len(b)}"] if len(a) != len(b) else []
    return out + [(i, k, x.get(k), y.get(k)) for i, (x, y) in enumerate(zip(a, b)) for k in sorted(x | y) if x.get(k) != y.get(k)]


def one(br, base, testn, data):
    res, theme = {}, os.environ.get("STARBASE_THEME") or "light"
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        r = s.ctx.request.post(s.base + f"/api/files?folder=ada&name=word-sections-{br}-{int(time.time())}.docx&as_is=1", data=data)
        s.need(r.status in (200, 201), "the Word file is in Drive", r.status)
        fid = r.json()["id"]
        path = f"/docs/?file={fid}&test"

        def saved(ok):
            """The file, once `ok` holds for it; else the last one read."""
            last = {}
            def look():
                if s.snapshot("shell.saveIcon") != "saved": return False
                r = s.ctx.request.get(s.base + f"/api/files/{fid}"); s.need(r.status == 200, "the file", r.status)
                last["it"] = read(r.body()); return ok(last["it"])
            s.wait_for(look, 40); s.need(last, "a saved file"); return last["it"]

        def press(name):
            s.wait_for(lambda: f"page:{name}" in (s.snapshot("targets") or {}), 10)
            x, y = s._locate(f"page:{name}"); s.click_xy(x, y); time.sleep(0.4)

        win = lambda: s.snapshot("shell.dialogs.pageSetup")
        shut = lambda: bool(s.wait_for(lambda: win() is None, 10))
        def show():
            s.click_text("menu:File"); s.click_text("Page setup"); s.need(s.wait_for(win, 10), "the window opens")

        s.open("docs", path=path); time.sleep(3)
        first = read(data)
        s.need([v["direction"] for v in first] == ["portrait", "landscape", "portrait"], "the seed is read", first)
        res["opening it doesn't write it"] = s.ctx.request.get(s.base + f"/api/files/{fid}").body() == data
        s.click_xy(640, 420, name="the page"); s.key("ctrl+a")
        show(); s.shot(f"{br}-{theme}-word-1-open")
        res["values that differ say Mixed"] = win()["wide"] is None and win()["pages"] == 2
        press("margins"); press("margins:Custom"); press("Bottom"); s.key("ctrl+a"); s.pg.keyboard.type("3")
        s.shot(f"{br}-{theme}-word-2-typed"); press("save"); res["closed"] = shut()
        # 3 cm is 1701 twentieths of a point.
        done = lambda f: len(f) == 3 and all(abs(int(v["bottom"]) - 1701) <= 1 for v in f)
        now = saved(done); changed = differences(first, now)
        print(f"[{br}] what the change did:", changed, flush=True)
        res["the margin is in the file, in every part"] = done(now)
        res["nothing else is"] = all(d[1] == "bottom" for d in changed)
        s.shot(f"{br}-{theme}-word-3-page")
        s.pg.goto("about:blank"); s.open("docs", path=path); time.sleep(3)
        res["there after a reload"] = [x["wide"] for x in s.hook("layout.pageInfo")["sections"]] == [False, True, False]
        # The wide part alone.
        here = s.hook("layout.pageInfo")["sections"][1]["from"]
        s.hook("select.range", anchor={"block": here, "off": 0}, focus={"block": here, "off": 0}); time.sleep(0.7)
        show(); press("to"); press("to:Pages"); press("margins"); press("margins:Narrow"); s.shot(f"{br}-{theme}-word-4-one-part")
        press("save"); shut()
        alone = saved(lambda f: len(f) == 3 and f[1]["left"] == "720"); changed = differences(now, alone)
        print(f"[{br}] what the second change did:", changed, flush=True)
        res["only the wide part changed"] = bool(changed) and all(d[0] == 1 and d[1] in ("top", "bottom", "left", "right", "column widths") for d in changed)
        s.key("ctrl+z"); res["one Ctrl+Z brings it back"] = differences(now, saved(lambda f: differences(now, f) == [])) == []
    ok = all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br} {theme}] {res}", flush=True)
    return not ok


def run(base, testn, browsers, data):
    fails = 0
    for br in browsers:
        try: fails += one(br, base, testn, data)
        except Exception as e: fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s630"))
        seed = open(os.path.join(HERE, "..", "stardocs/app/src/testdata", SEED), "rb").read()
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsword630", pyname="docs_word_input.py", extra={SEED: seed}, shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(arg("--base"), int(arg("--testn", 0)) or None, (arg("--browsers") or "chromium,firefox").split(","),
                      open(os.path.join(HERE, SEED), "rb").read()) else 0)
