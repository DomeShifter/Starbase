#!/usr/bin/env python3
"""Card 646, real input: the Slides toolbar in the order the apps share, and the font size box of Slides and Docs.
Judged by the slides and the document, so that it also runs against a build without the change (and fails there).
Args: BASE_URL --browser chromium|firefox [--shots DIR]. Needs starbase_ui.py (~/.claude/tools)."""
import json, os, re, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    shots = args[args.index("--shots") + 1] if "--shots" in args else None
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/c646-in", pyname="p.py", shots_to=shots))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails, ran = [], 0
PURPLE = "r: 112, g: 48, b: 160"
WEIGHT = 97  # from the Border weight row to "3 pt"
# In the bar before this card, at every width from 1200 (the last five from 1280).
BEFORE = ["New slide", "Undo", "Redo", "Select", "Text box", "Insert image", "Shape", "Insert table", "Add comment", "Font family",
          "Decrease font size", "Increase font size", "Bold", "Italic", "Underline", "Left align", "Centre align", "Right align",
          "Bulleted list", "Numbered list", "Decrease indent", "Increase indent", "Clear formatting",
          "Text colour", "Highlight colour", "Fill colour", "Border colour", "Border weight"]


def check(name, ok, detail=""):
    global ran
    ran += 1
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def tgts(s): return (s.snapshot() or {}).get("targets") or {}
def fills(s): return re.findall(r"fill: .{0,90}", dump(s))
def dump(s): return s.snapshot("shapeDump") or ""


def at(s, name):
    """Where a tool is, whatever keys stand behind its name."""
    t = tgts(s)
    return next((v for k, v in t.items() if k == name or k.startswith(name + " (")), None)


def tool(s, name):
    p = at(s, "tool:" + name)
    if p: s.click_xy(*p)
    time.sleep(0.8)
    return bool(p)


def wide(s, w, h=800):
    s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(1.5)


def box(s, rect, text):
    i = s.hook("insert.textBox", rect=rect)["id"]
    s.hook("text.edit", id=i); s.hook("text.insert", text=text)
    return i


def slides(s):
    wide(s, 1440); s.open("slides"); time.sleep(3)
    for w in (1200, 1280, 1440, 1920):
        wide(s, w)
        gone = [n for n in (BEFORE if w > 1200 else BEFORE[:-5]) if not at(s, "tool:" + n)]
        check(f"at {w} everything that was in the bar is in it", not gone, gone)
    wide(s, 1440)
    box(s, [20, 230, 920, 280], "The other text"); box(s, [20, 20, 400, 60], "First"); time.sleep(1)

    before = dump(s)
    s.click_xy(*tgts(s)["toolbar:size"]); s.pg.keyboard.type("44"); time.sleep(0.5)
    s.shot(f"{br}-size-list")
    s.click_xy(430, 393)
    check("a typed size and a click on other text change nothing", dump(s) == before, "the size went to the text that was clicked")
    for _ in range(3): s.click_xy(430, 393)
    s.pg.keyboard.type("Q"); time.sleep(1)
    check("control: the click did reach the other text", dump(s) != before)
    s.key("ctrl+a")
    s.click_xy(*tgts(s)["toolbar:size"]); s.pg.keyboard.type("33"); s.pg.keyboard.press("Enter"); time.sleep(1)
    check("Enter applies it", (s.snapshot("format") or {}).get("size") == 33, s.snapshot("format"))

    check("Justified is a button", tool(s, "Justified") and (s.snapshot("format") or {}).get("align") == "just", s.snapshot("format"))
    check("Strikethrough is a button", tool(s, "Strikethrough") and (s.snapshot("format") or {}).get("strike") is True)
    check("Paint format is a button", tool(s, "Paint format") and (s.snapshot("format") or {}).get("painter") is True)
    tool(s, "Paint format")
    s.shot(f"{br}-lit")

    p = at(s, "tool:Zoom")
    w0 = s.snapshot("shell.toolbar")
    if p:
        s.click_xy(*p); time.sleep(0.6); s.shot(f"{br}-zoom-list")
        s.click_xy(p[0], p[1] + 14 + 10 + 32 * 6.5); time.sleep(1)
        s.shot(f"{br}-zoom-150")
    check("the zoom list", bool(p), w0)

    # The lists inside the "..." menu.
    s.hook("shape.insert", preset="rect", rect=[500, 60, 300, 300]); s.hook("shape.fill", color="FF0000")
    s.hook("shape.insert", preset="rect", rect=[60, 60, 300, 300]); time.sleep(1)
    wide(s, 900)
    before = dump(s)
    s.click_xy(*tgts(s)["toolbar:more"]); time.sleep(0.8)
    row = at(s, "tool:Fill colour")
    check("Fill colour is in the ... menu at 900", bool(row), sorted(tgts(s)))
    tool(s, "Fill colour"); s.pg.mouse.move(row[0] + 4, row[1]); time.sleep(0.8)
    s.shot(f"{br}-more-fill")
    check("its list and the menu stay open", bool(at(s, "tool:Fill colour")), sorted(tgts(s)))
    # Real clicks in the lists (places at 900x800, from the picture above).
    s.click_xy(265, 403); time.sleep(0.6)
    check("a colour picked in it is used", PURPLE in dump(s), fills(s))
    if not at(s, "tool:Border weight"): s.click_xy(*tgts(s)["toolbar:more"]); time.sleep(0.8)
    now = dump(s)
    tool(s, "Border weight"); s.shot(f"{br}-more-weight")
    if at(s, "tool:Border weight"): s.click_xy(at(s, "tool:Border weight")[0] - 230, at(s, "tool:Border weight")[1] + WEIGHT); time.sleep(0.6)
    check("a border weight picked in it is used", dump(s) != now, dump(s)[-300:])
    if not at(s, "tool:Fill colour"): s.click_xy(*tgts(s)["toolbar:more"]); time.sleep(0.8)
    tool(s, "Fill colour"); s.click_xy(116, 505); time.sleep(1); s.shot(f"{br}-eyedropper")
    now = dump(s)
    s.click_xy(880, 300); time.sleep(1.5); s.shot(f"{br}-eyedropped")
    check("the Eyedropper gives the colour under it to the fill", dump(s) != now and PURPLE not in dump(s), fills(s))
    s.key("Escape"); s.key("Escape"); time.sleep(0.5)
    wide(s, 1440)


def viewer(br_, s2ctx=None):
    with U.Session(br, base=base, outdir="shots", theme="light") as s:
        s.sign_in("bob")
        ada = s.pg.context.browser.new_context(base_url=base).request

        def call(path, data):
            r = ada.post(path, data=json.dumps(data))
            assert r.status in (200, 201), f"{path}: {r.status} {r.text()[:200]}"
            return r
        call("/api/login", {"username": "ada", "password": "adapassword"})
        fid = call(f"/api/new?kind=slides&name={s.unique('c646')}&folder=&token=c{time.time_ns()}", {}).json()["id"]
        call(f"/api/files/{fid}/sharing", {"people": {"bob": "view"}})
        wide(s, 1440)
        s.open("slides", path=f"/slides/?file={fid}&test"); time.sleep(3)
        check("viewer: control: it is view-only", (s.snapshot("shell") or {}).get("viewOnly") is True)
        n = s.snapshot("slides")
        tool(s, "New slide")
        check("viewer: New slide does nothing", s.snapshot("slides") == n)
        s.shot(f"{br}-viewer")
        pages = len(s.pg.context.pages)
        p = at(s, "tool:Print")
        if p:
            s.click_xy(*p); s.pg.wait_for_timeout(5000)  # (not time.sleep: the new tab is only seen while the browser may speak)
        new = s.pg.context.pages[pages:]
        check("viewer: Print opens the slides as a PDF", len(new) == 1 and new[0].url.startswith("blob:"), (p, [x.url for x in new], s.snapshot("status")))
        for x in new: x.close()


def docs(s):
    wide(s, 1440); s.open("docs"); time.sleep(3)
    s.click_xy(720, 420); s.pg.keyboard.type("First"); s.pg.keyboard.press("Enter"); s.pg.keyboard.type("Second"); time.sleep(1)
    size = lambda: (s.snapshot("format") or {}).get("size")
    was = size()
    where = tgts(s).get("toolbar:size") or [537, tgts(s)["chrome:toolbar"][1]]
    s.click_xy(*where); s.pg.keyboard.type("40"); time.sleep(0.5)
    s.shot(f"{br}-docs-size-list")
    s.click_xy(900, 600)
    check("docs: a typed size and a click on the page change nothing", size() == was, (was, size()))
    s.click_xy(900, 600); s.pg.keyboard.type("Q"); time.sleep(1)
    check("docs: control: the page has the keyboard", (s.snapshot("words") or 0) and size() == was, (s.snapshot("words"), size()))
    s.click_xy(*where); s.pg.keyboard.type("33"); s.pg.keyboard.press("Enter"); time.sleep(1)
    check("docs: Enter applies it", size() == 33, size())


with U.Session(br, base=base, outdir="shots", theme="light") as s:
    s.sign_in("ada")
    for part in (slides, docs):
        try:
            part(s)
        except Exception as e:  # noqa: BLE001
            check(f"{part.__name__}: ran to its end", False, repr(e))
try:
    viewer(br)
except Exception as e:  # noqa: BLE001
    check("viewer: ran to its end", False, repr(e))
print(f"RAN {ran} checks, {len(fails)} failed: {fails}")
sys.exit(1 if fails or ran < 15 else 0)
