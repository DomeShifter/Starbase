#!/usr/bin/env python3
"""Card 624: a Word file with borders keeps everything that wasn't changed, in the real app with real clicks.
word-borders.docx (written by hand with Word's markup, not by Word) is put in Drive and opened; one paragraph gets another
border colour. The saved file is compared with the ORIGINAL, paragraph by paragraph: borders, background, style, text,
boxes round words, highlight, page border, and the frame a style draws. One Ctrl+Z brings the file back; after a reload
the new colour is there.
word-shaded.docx has a paragraph style ("Code") that shades its text: a yellow background goes on the paragraph alone, and the
saved file's words are as they were.
Over a paragraph whose style ("Framed") has a background the window says that None makes it white; over another it doesn't.
Pictures: SHOTS, STARBASE_THEME=light|dark.
    card624-word-file-input.py --testn 54 [--browsers chromium]
"""
import io, os, sys, time, zipfile
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
SEED, SHADED = "word-borders.docx", "word-shaded.docx"
W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
SIDES = ("top", "left", "bottom", "right", "between")


def line(e):
    """A line as Word reads it; no element, "none" and "nil" are all no line."""
    if e is None or e.get(W + "val") in ("none", "nil"): return None
    return (e.get(W + "val"), int(e.get(W + "sz") or 0), int(e.get(W + "space") or 0), (e.get(W + "color") or "auto").lower())


def fill(e):
    f = (e.get(W + "fill") or "auto").lower() if e is not None else "auto"
    return None if f == "auto" else f


def read(data):
    z = zipfile.ZipFile(io.BytesIO(data))
    root = ET.fromstring(z.read("word/document.xml"))
    framed = [s for s in ET.fromstring(z.read("word/styles.xml")).iter(W + "style") if s.get(W + "styleId") == "Framed"]
    out = []
    for p in root.iter(W + "p"):
        pr = p.find(W + "pPr")
        get = lambda name: pr.find(W + name) if pr is not None else None
        style, box = get("pStyle"), get("pBdr")
        runs = []
        for r in p.iter(W + "r"):
            rp = r.find(W + "rPr")
            at = lambda name: rp.find(W + name) if rp is not None else None
            hl = at("highlight")
            look = (line(at("bdr")), hl.get(W + "val") if hl is not None else None, fill(at("shd")))
            text = "".join(t.text or "" for t in r.iter(W + "t"))
            if runs and runs[-1][1] == look: runs[-1] = (runs[-1][0] + text, look)
            elif text: runs.append((text, look))
        out.append({"style": style.get(W + "val") if style is not None else None, "background": fill(get("shd")), "runs": runs,
                    **{k: line(box.find(W + k)) if box is not None else None for k in SIDES}})
    pg = root.find(f".//{W}pgBorders")
    rest = {"page " + k: line(pg.find(W + k)) for k in SIDES[:4]} if pg is not None else {}
    for s in framed:
        rest |= {"style " + k: line(s.find(f"{W}pPr/{W}pBdr/{W}{k}")) for k in SIDES} | {"style background": fill(s.find(f"{W}pPr/{W}shd"))}
    return out, rest


def differences(a, b):
    out = [f"{len(a[0])} paragraphs became {len(b[0])}"] if len(a[0]) != len(b[0]) else []
    out += [(i, k, x[k], y[k]) for i, (x, y) in enumerate(zip(a[0], b[0])) for k in x if x[k] != y[k]]
    return out + [(k, a[1].get(k), b[1].get(k)) for k in sorted(a[1] | b[1]) if a[1].get(k) != b[1].get(k)]


def shaded(br, base, testn, data, res):
    with Session(br, testn=testn, base=base, outdir="shots") as s:
        s.sign_in("ada")
        r = s.ctx.request.post(s.base + f"/api/files?folder=ada&name=word-shaded-{br}-{int(time.time())}.docx&as_is=1", data=data)
        s.need(r.status in (200, 201), "the shaded Word file is in Drive", r.status)
        fid = r.json()["id"]
        first = read(data)[0]; s.need([p["style"] for p in first] == ["Code", "Code"] and not any(x[1] != (None, None, None) for x in first[0]["runs"]), "the seed", first)
        s.open("docs", path=f"/docs/?file={fid}&test"); time.sleep(3)
        s.hook("select.range", anchor={"block": 0, "off": 3}, focus={"block": 0, "off": 3}); time.sleep(0.7)
        s.click_text("menu:Format"); s.click_text("Borders and shading")
        for name in ("background", "background:Yellow", "save"):
            s.wait_for(lambda: f"borders:{name}" in (s.snapshot("targets") or {}), 10)
            if name == "save": time.sleep(0.5); s.shot(f"{br}-shaded-1-yellow")
            x, y = s._locate(f"borders:{name}"); s.click_xy(x, y)
        last = {}
        def look():
            if s.snapshot("shell.saveIcon") != "saved": return False
            r = s.ctx.request.get(s.base + f"/api/files/{fid}"); last["it"] = read(r.body())[0]
            return last["it"][0]["background"] == "ffff00"
        s.wait_for(look, 40); s.shot(f"{br}-shaded-2-page")
        after = last.get("it") or [{}]
        print(f"[{br}] the shaded file's words before and after:", [p["runs"] for p in first], [p.get("runs") for p in after], flush=True)
        res["shaded: the paragraph is yellow"] = after[0].get("background") == "ffff00"
        res["shaded: the words are as they were"] = [p["runs"] for p in first] == [p.get("runs") for p in after]


def one(br, base, testn, data, style_shaded):
    res, theme = {}, os.environ.get("STARBASE_THEME") or "light"
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        r = s.ctx.request.post(s.base + f"/api/files?folder=ada&name=word-borders-{br}-{int(time.time())}.docx&as_is=1", data=data)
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
            s.wait_for(lambda: f"borders:{name}" in (s.snapshot("targets") or {}), 10)
            x, y = s._locate(f"borders:{name}"); s.click_xy(x, y)

        win = lambda: s.snapshot("shell.dialogs.borders")
        def show():
            s.click_text("menu:Format"); s.click_text("Borders and shading"); s.need(s.wait_for(win, 10), "the window opens")

        s.open("docs", path=path); time.sleep(3)
        r = s.ctx.request.get(s.base + f"/api/files/{fid}")
        res["opening it doesn't write it"] = r.body() == data
        first = read(data); s.need(len(first[0]) == 7 and len(first[1]) == 10 and first[1]["style top"] and first[1]["page top"], "the seed is read", first)
        s.hook("select.range", anchor={"block": 0, "off": 3}, focus={"block": 0, "off": 3}); time.sleep(0.7)
        show(); s.shot(f"{br}-word-1-open"); press("colour"); press("colour:Red"); s.shot(f"{br}-word-2-red"); press("save")
        res["closed"] = bool(s.wait_for(lambda: win() is None, 10))
        is_red = lambda f: f[0][0]["top"] and f[0][0]["top"][3] == "ff0000"
        red = saved(is_red)
        res["the colour is in the file"] = bool(is_red(red))
        s.shot(f"{br}-word-3-page")
        s.click_xy(1000, 700, name="the page"); s.key("ctrl+z")
        back = saved(lambda f: f[0][0] == first[0][0])
        res["one Ctrl+Z brings the paragraph back"] = back[0][0] == first[0][0]
        known = differences(first, back)
        print(f"[{br}] original against the file after Ctrl+Z:", known, flush=True)
        res["nothing differs from the original then"] = known == []
        changed = differences(back, red)
        print(f"[{br}] what the change did:", changed, flush=True)
        res["only the four colours changed"] = [d[:2] for d in changed] == [(0, k) for k in SIDES[:4]] and all(
            a[:3] == b[:3] and b[3] == "ff0000" for _, _, a, b in changed)
        s.key("ctrl+z"); time.sleep(8)
        res["there was one step"] = differences(back, saved(lambda f: True)) == []
        s.key("ctrl+y"); again = saved(is_red); res["Ctrl+Y does it again"] = differences(red, again) == []
        s.pg.goto("about:blank"); s.open("docs", path=path); time.sleep(3)
        s.hook("select.range", anchor={"block": 0, "off": 3}, focus={"block": 0, "off": 3}); time.sleep(0.7)
        show(); s.shot(f"{br}-word-4-reopened"); print(f"[{br}] reopened:", win(), flush=True)
        said = lambda: "borders:style-background" in (s.snapshot("targets") or {})
        res["no word about a style's background here"] = not said()
        press("cancel"); s.wait_for(lambda: win() is None, 10)
        s.hook("select.range", anchor={"block": 2, "off": 3}, focus={"block": 2, "off": 3}); time.sleep(0.7)
        show(); res["None over a style's background is explained"] = said(); s.shot(f"{br}-{theme}-word-5-style")
        press("background"); s.shot(f"{br}-{theme}-word-6-none"); press("background:None"); s.shot(f"{br}-{theme}-word-7-white")
        press("cancel"); res["reopened, the file is the same"] = differences(red, saved(lambda f: True)) == []
    shaded(br, base, testn, style_shaded, res)
    ok = all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
    return not ok


def run(base, testn, browsers, data, style_shaded):
    fails = 0
    for br in browsers:
        try: fails += one(br, base, testn, data, style_shaded)
        except Exception as e: fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s624"))
        seeds = {n: open(os.path.join(HERE, "..", "stardocs/app/src/testdata", n), "rb").read() for n in (SEED, SHADED)}
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsword624", pyname="docs_word_input.py", extra=seeds, shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(arg("--base"), int(arg("--testn", 0)) or None, (arg("--browsers") or "chromium,firefox").split(","),
                      *(open(os.path.join(HERE, n), "rb").read() for n in (SEED, SHADED))) else 0)
