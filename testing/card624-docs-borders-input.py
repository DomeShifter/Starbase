#!/usr/bin/env python3
"""Card 624, real mouse and keys: Docs > Format > Borders and shading, and Page border.
 1. A box through the menu; the words are typed as text, never into the window. Saved, reloaded: still there.
 2. The same words boxed again through a selection of all of them: one box. None takes it off, Ctrl+Z gives it back.
 3. Three paragraphs: one box; a cursor in the middle one offers All 3 paragraphs.
 4. Keys: Escape closes a list and then the window; Enter saves; what is typed after that goes to the page.
 5. Page border.
 6. A box round all the words of a bordered paragraph stays when one side goes, and a line says so.
 7. Page border in a second section names its pages.
Pictures of the window for a look at them (SHOTS, STARBASE_THEME=light|dark).
    card624-docs-borders-input.py --testn 38 [--browsers chromium]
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
                win = lambda: s.snapshot("shell.dialogs.borders")
                shut = lambda: s.wait_for(lambda: win() is None, 10)

                def press(name):
                    s.wait_for(lambda: f"borders:{name}" in (s.snapshot("targets") or {}), 10)
                    x, y = s._locate(f"borders:{name}"); s.click_xy(x, y)

                def show(item="Borders and shading"):
                    s.click_text("menu:Format"); s.click_text(item)
                    return s.wait_for(win, 10)

                def select(a, b):
                    s.hook("select.range", anchor={"block": a[0], "off": a[1]}, focus={"block": b[0], "off": b[1]})
                    time.sleep(0.7)

                sides = lambda: (win() or {}).get("sides")
                boxed = ["One(true)"] * 4
                s.sign_in("ada"); s.open("docs"); time.sleep(3)
                s.click_xy(640, 420); typ("Things to bring to the picnic")
                # 1
                show(); s.shot(f"{br}-{theme}-1-open")
                res["nothing to save"] = win()["apply"] is False
                typ("x"); press("box"); s.shot(f"{br}-{theme}-2-box"); press("save")
                res["closed"] = shut()
                res["the text is untouched"] = "picnicx" not in s.snapshot("text")
                time.sleep(6)
                url = s.pg.url; s.pg.goto("about:blank"); s.open("docs", path="/" + url.split("/", 3)[3]); time.sleep(3)
                s.click_xy(640, 420); show()
                res["there after a reload"] = sides() == boxed
                press("cancel"); shut()
                # 2
                select((0, 0), (0, 29)); show(); press("box"); press("width"); press("width:2.25"); press("save"); shut()
                select((0, 3), (0, 3)); show()
                res["one box, 2.25 pt"] = sides() == boxed and "2.25" in win()["width"] and not win()["wordBoxes"]
                press("none"); press("save"); shut()
                show(); res["none"] = sides() == ["One(false)"] * 4; press("cancel"); shut()
                s.key("ctrl+z"); show(); res["undo"] = sides() == boxed
                press("remove-all"); press("background"); press("background:Pale yellow"); s.shot(f"{br}-{theme}-3-background"); press("save"); shut()
                # 3
                s.click_xy(640, 500); s.key("End"); s.key("Return"); typ("Sandwiches"); s.key("Return"); typ("Lemonade")
                select((0, 0), (2, 8)); show(); press("box"); press("line"); s.shot(f"{br}-{theme}-4-lines"); press("line:Dashed")
                press("colour"); s.shot(f"{br}-{theme}-5-colours"); press("colour:Blue"); press("save"); shut()
                select((1, 2), (1, 2)); show(); s.shot(f"{br}-{theme}-6-three")
                res["all three"] = win()["parts"] == ["All 3 paragraphs", "This paragraph"] and win()["part"] == 0
                press("cancel"); shut(); s.shot(f"{br}-{theme}-7-page")
                # words
                select((1, 0), (1, 4)); show(); press("box"); s.shot(f"{br}-{theme}-8-words")
                res["words"] = win()["part"] == 0 and win()["parts"][0] == "Selected words"
                press("save"); shut()
                # 4
                select((2, 8), (2, 8)); show(); press("line"); s.key("Escape")
                res["escape closes the list"] = win() is not None
                s.key("Escape"); res["escape closes the window"] = shut()
                show(); press("background"); press("background:custom"); s.shot(f"{br}-{theme}-9-mix"); press("mix:cancel"); press("cancel"); shut()
                typ("!"); res["the page has the keyboard"] = "Lemonade!" in s.snapshot("text")
                # a list: the bullets stand in the box, and it is one box
                select((0, 0), (2, 8)); s.hook("para.bullets"); time.sleep(0.7)
                show(); s.shot(f"{br}-{theme}-12-bullets")
                res["a list is one box"] = sides() == boxed
                press("cancel"); shut(); s.shot(f"{br}-{theme}-13-bullets-page")
                # 5
                show("Page border"); press("box"); s.shot(f"{br}-{theme}-10-page-border"); press("save"); res["page border saved"] = shut()
                s.shot(f"{br}-{theme}-11-page"); show("Page border"); res["page border"] = sides() == boxed; press("cancel"); shut()
                # 6
                select((0, 0), (0, 29)); s.hook("format.border"); time.sleep(0.7)
                note = lambda: (win() or {}).get("note") or ""
                show(); press("top"); s.shot(f"{br}-{theme}-14-note")
                res["a side leaves the words' box"] = note().startswith("The box around") and note().endswith("stays.") and sides()[0] == "One(false)"
                press("save"); shut(); s.shot(f"{br}-{theme}-15-note-page"); show(); press("top")
                res["it is still there after saving"] = note().endswith("stays."); press("cancel"); shut()
                # 7
                end = lambda: (s.click_xy(640, 500), s.key("ctrl+End"), time.sleep(0.5))
                end(); s.key("ctrl+Return"); typ("Two"); s.hook("layout.break", kind="nextPage"); time.sleep(0.7)
                typ("Three"); s.key("ctrl+Return"); typ("Four"); s.key("ctrl+Return"); typ("Five")
                show("Page border"); s.shot(f"{br}-{theme}-16-section"); print(f"[{br}] sections:", win()["parts"], flush=True)
                res["the section names its pages"] = win()["parts"] == ["Whole document", "This section, pages 3 to 5"]; press("cancel"); shut()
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
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/s624"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsborders624", pyname="docs_borders_input.py", shots_to=out,
                              env=f"STARBASE_THEME={os.environ.get('STARBASE_THEME', 'light')}"))
    sys.exit(1 if run(base, testn) else 0)
