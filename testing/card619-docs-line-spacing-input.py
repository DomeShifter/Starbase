#!/usr/bin/env python3
"""Card 619: Docs' line spacing menu with real clicks and keys, Chromium + Firefox, light + dark.
Two selected paragraphs: 1.25 from the toolbar's menu, 1.35 typed in Custom (the menu stays open), plus, Ctrl+Z
back one step at a time, the same through Format, Escape gives the page the keyboard back. The saved .docx says
what was chosen (240ths of a line), and a reload shows it again. Pictures: menu-<place>-<value>-<browser>-<theme>.png.
Run: card619-docs-line-spacing-input.py --testn N"""
import io, os, re, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS, THEMES = ["chromium", "firefox"], ["light", "dark"]


def arg(name, default=None):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else default


def one(br, theme, base, testn):
    bad = []
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        tag = f"{br}-{theme}"

        def check(name, ok, detail=""):
            print(("PASS " if ok else "FAIL ") + f"[{tag}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
            if not ok: bad.append(name)

        def at(name):
            t = s.wait_for(lambda: (s.snapshot("targets") or {}).get(name), 10)
            s.need(t, f"target {name}")
            return t

        def click(name): s.click_xy(*at(name), name=name)
        def is_open(): return "line-spacing:field" in (s.snapshot("targets") or {})

        def spacings():
            """The saved file's line spacing per paragraph, in 240ths; asks until the page says it is saved."""
            s.need(s.wait_for(lambda: s.snapshot("shell.saveIcon") == "saved", 60), "the document is saved")
            r = s.ctx.request.get(s.base + f"/api/files/{fid}")
            s.need(r.status == 200, "the saved file", r.status)
            xml = zipfile.ZipFile(io.BytesIO(r.body())).read("word/document.xml").decode()
            return [int(m) if m else None for m in (
                (re.search(r'<w:spacing[^>]*w:line="(\d+)"', p) or [None, None])[1] for p in re.findall(r"<w:p[ >].*?</w:p>", xml, re.S))][:2]

        def saved_as(want):
            """Saves can lag the click: the file must come to `want` and stay the last word."""
            got = s.wait_for(lambda: spacings() == want and want, 40)
            return got or spacings()

        def shot(name):
            f, m = at("line-spacing:field"), at("spacing:Single")
            s.pg.mouse.move(5, 700); s.pg.wait_for_timeout(500)
            x, y = max(0, m[0] - 220), max(0, m[1] - 130)
            s.pg.screenshot(path=f"shots/menu-{name}-{tag}.png", clip={"x": x, "y": y, "width": 520, "height": min(690, f[1] + 330 - y)})

        def enter(text):
            click("line-spacing:field"); s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(text, delay=40); s.pg.keyboard.press("Enter"); s.pg.wait_for_timeout(500)

        s.sign_in("ada"); s.pg.set_viewport_size({"width": 1440, "height": 900}); s.open("docs")
        fid = re.search(r"file=([^&]+)", s.pg.evaluate("location.href"))[1]
        page = s.need(s.wait_for(lambda: s.snapshot("shell.pageRects"), 20), "the page is drawn") or s.snapshot("shell.pageRects")
        s.click_xy(page[0][0] + 200, page[0][1] + 150)
        s.pg.keyboard.type("Alpha", delay=40); s.pg.keyboard.press("Enter"); s.pg.keyboard.type("Bravo", delay=40)
        s.pg.keyboard.press("Control+a"); s.pg.wait_for_timeout(300)

        click("toolbar:line-spacing"); click("spacing:1.25")
        check("a choice closes the menu", not is_open())
        got = saved_as([300, 300]); check("1.25 is in the saved file for both", got == [300, 300], got)
        click("toolbar:line-spacing"); shot("toolbar-1.25")
        enter("1.35")
        check("the menu stays open after Enter", is_open())
        shot("toolbar-1.35")
        got = saved_as([324, 324]); check("1.35 is in the saved file for both", got == [324, 324], got)
        click("line-spacing:plus")
        check("the menu stays open after plus", is_open())
        got = saved_as([336, 336]); check("plus makes it 1.4", got == [336, 336], got)
        s.pg.keyboard.press("Control+z"); got = saved_as([324, 324]); check("Ctrl+Z takes plus back", got == [324, 324], got)
        s.pg.keyboard.press("Control+z"); got = saved_as([300, 300]); check("Ctrl+Z takes 1.35 back", got == [300, 300], got)
        s.pg.keyboard.press("Escape"); s.pg.wait_for_timeout(400)
        check("Escape closes the menu", not is_open())

        click("menu:Format"); click("Line and paragraph spacing"); s.pg.wait_for_timeout(400)
        enter("1,75")
        check("Format: the menu stays open after Enter", is_open())
        shot("format-1.75")
        got = saved_as([420, 420]); check("Format: 1,75 with a comma", got == [420, 420], got)
        enter("2.2"); shot("format-2.2"); enter("99"); shot("format-refused")
        s.pg.keyboard.press("Escape"); s.pg.wait_for_timeout(400)
        s.pg.keyboard.press("Control+End"); s.pg.keyboard.type("!", delay=40); s.pg.wait_for_timeout(500)
        text = s.snapshot("text") or ""
        check("after Escape the page has the keyboard, and no typed number is in the text", text.split() == ["Alpha", "Bravo!"], repr(text))
        got = saved_as([528, 528]); check("99 changed nothing: still 2.2", got == [528, 528], got)

        s.open("docs", path=f"/docs/?file={fid}&test"); s.pg.wait_for_timeout(1500)
        click("toolbar:line-spacing"); shot("reload-2.2")
        got = saved_as([528, 528]); check("the spacing is there after a reload", got == [528, 528], got)
    return len(bad)


def run(base, testn):
    fails = 0
    for br in (arg("--browsers") or ",".join(BROWSERS)).split(","):
        for theme in THEMES:
            fails += one(br, theme, base, testn)
    print("ALL PASS" if not fails else f"{fails} FAILED", flush=True)
    return fails


if __name__ == "__main__":
    if "--remote" not in sys.argv:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-briefs/linespacing"))
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/card619", pyname="card619_input.py", shots_to=out))
    n = arg("--testn")
    sys.exit(1 if run(arg("--base"), int(n) if n else None) else 0)
