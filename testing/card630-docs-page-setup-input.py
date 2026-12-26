#!/usr/bin/env python3
"""Card 630, real mouse and keys: Docs > File > Page setup.
 1. One choice of pages, centimetres (the account's English is British). Landscape saved, reloaded, undone.
 2. A selected paragraph on a page of its own; then everything selected and one margin changed: the wide page
    stays wide. Mixed values say so. One Undo each.
 3. Keys: typed text goes to the window only; Escape closes a list, then the window; Enter saves a typed number.
 4. A table on a page of its own.
 5. A low window keeps Cancel and Save, and the rest scrolls.
Pictures for a look at them (SHOTS, STARBASE_THEME=light|dark).
    card630-docs-page-setup-input.py --testn 38 [--browsers chromium]
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])
    time.sleep(1)


def run(base, testn):
    fails = 0
    theme = os.environ.get("STARBASE_THEME") or "light"
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                res = {}
                win = lambda: s.snapshot("shell.dialogs.pageSetup")
                shut = lambda: s.wait_for(lambda: win() is None, 10)
                shot = lambda name: s.shot(f"{br}-{theme}-{name}")

                def press(name):
                    s.wait_for(lambda: f"page:{name}" in (s.snapshot("targets") or {}), 10)
                    x, y = s._locate(f"page:{name}"); s.click_xy(x, y); time.sleep(0.4)

                def pick(what, name):
                    press(what); press(f"{what}:{name}")

                def show():
                    s.click_text("menu:File"); s.click_text("Page setup")
                    return s.wait_for(win, 10)

                def select(a, b):
                    s.hook("select.range", anchor={"block": a[0], "off": a[1]}, focus={"block": b[0], "off": b[1]})
                    time.sleep(0.7)

                def pages():
                    time.sleep(1)
                    return [x["wide"] for x in s.hook("layout.pageInfo")["sections"]]

                left = lambda: [round(x["left"], 1) for x in s.hook("layout.pageInfo")["sections"]]
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); typ("The results of the garden survey")
                # 1
                show(); shot("1-open")
                res["one choice, in cm"] = win()["choices"] == ["Whole document"] and "page:to" not in s.snapshot("targets")
                res["nothing to save"] = win()["save"] is False
                typ("x"); press("landscape"); shot("2-landscape"); press("save"); res["closed"] = shut()
                res["the text is untouched"] = "surveyx" not in s.snapshot("text")
                res["wide"] = pages() == [True]
                time.sleep(6)
                url = s.pg.url; s.pg.goto("about:blank"); s.open("docs", path="/" + url.split("/", 3)[3]); time.sleep(3)
                res["there after a reload"] = pages() == [True]
                s.click_xy(640, 420); show(); press("portrait"); press("save"); shut()
                res["and back"] = pages() == [False]
                s.key("ctrl+z"); res["undo"] = pages() == [True]
                s.key("ctrl+y"); res["redo"] = pages() == [False]
                # 2
                s.key("ctrl+End"); s.key("Return"); typ("A wide drawing of all the beds"); s.key("Return"); typ("What we learned from it")
                select((1, 0), (1, 6)); show(); press("to"); shot("3-apply-to"); press("to:Selected"); press("landscape"); shot("4-selected"); press("save"); shut()
                res["a page of its own"] = pages() == [False, True, False]; shot("5-result")
                s.click_xy(640, 420); s.key("ctrl+a"); show(); shot("6-mixed")
                res["mixed"] = win()["wide"] is None and win()["pages"] == 2 and "Where pages differ" in (win()["note"] or "")
                pick("margins", "Custom"); press("Left"); s.key("ctrl+a"); typ("3"); shot("7-custom")
                s.key("Return"); res["enter saves the typed number"] = shut()
                res["only the left margin, wide stays wide"] = pages() == [False, True, False] and left() == [85.0] * 3
                shot("8-result")
                s.key("ctrl+z"); res["one undo"] = left() == [56.7] * 3 and pages() == [False, True, False]
                # 3
                show(); press("paper"); shot("9-papers"); s.key("Escape"); time.sleep(0.5)
                res["escape closes the list"] = win() is not None
                s.key("Escape"); res["escape closes the window"] = shut()
                # 4
                s.key("ctrl+End"); s.key("Return"); s.hook("insert.table", rows=3, cols=3); time.sleep(1)
                show(); pick("to", "Table"); press("landscape"); shot("10-table")
                res["the table's words"] = win()["note"] == "The table moves to a page of its own."
                press("save"); shut(); res["the table's page"] = pages()[:4] == [False, True, False, True]
                # 5
                s.pg.set_viewport_size({"width": 1200, "height": 500}); time.sleep(2)
                show(); press("more"); shot("11-low")
                y = lambda n: s.snapshot("targets")[f"page:{n}"][1]
                res["low window"] = y("save") < 465 and y("cancel") < 465
                press("cancel"); shut()
                s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
                show(); press("more"); shot("12-more"); press("cancel"); shut()
                ok = all(res.values())
                print(f"{'PASS' if ok else 'FAIL'} [{br} {theme}] {res}", flush=True)
                fails += not ok
        except Exception as e:
            fails += 1; print(f"FAIL [{br} {theme}] {type(e).__name__}: {str(e)[:300]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s630"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docspage630", pyname="docs_page_input.py", shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(base, testn) else 0)
