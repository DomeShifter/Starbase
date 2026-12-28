#!/usr/bin/env python3
"""Card 639 with a real mouse and real keys: Slides' File, Edit, View, Insert and Format are the shared menus. Their
rows stand in the shared order, each opens its own thing, and the keys they show work with a shape picked, in slide
text and in the speaker notes, without the browser doing anything of its own.
Run:  card639-slides-menus-input.py [--testn N] [--browser chromium|firefox] [--pictures]
      Shots: shots/card639m-*.png. --pictures only takes the menus of the three apps. Exit 1 on a FAIL, 3 = can't judge."""
import argparse, json, os, re, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session

NEEDS = {}
MENUS = {
    "File": ["New presentation", "Open", "Share", "Download", "Export…", "Rename", "Move to bin", "Version history", "Page setup",
             "Slide numbers, date and footer", "Print"],
    "Edit": ["Undo", "Redo", "Cut", "Copy", "Paste", "Paste without formatting", "Select all", "Delete", "Duplicate",
             "Find and replace"],
    "View": ["Slideshow", "Presenter view", "Normal", "Grid view", "Speaker notes", "Comments", "Guides", "Show ruler",
             "Zoom in", "Zoom out", "Fit", "Show the menus", "Full screen"],
    "Insert": ["Image", "Table", "Chart", "Text box", "Shape", "Diagram", "Audio", "Video", "Link", "Comment",
               "Special characters", "New slide", "Slide numbers"],
    "Format": ["Text", "Align and indent", "Line and paragraph spacing", "Bullets and numbering", "Font…",
               "Size and position", "Alt text", "Clear formatting"],
}
TEXT = ["Bold", "Italic", "Underline", "Strikethrough", "Superscript", "Subscript", "Increase font size", "Decrease font size"]
HISTORY, BARS, STRIKE, OPEN = "ctrl+alt+shift+h", "ctrl+shift+f", "ctrl+shift+x", "ctrl+o"
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:300], flush=True)
    if not ok:
        failed.append(name)
    return ok


def targets(s): return s.snapshot("targets") or {}
def history(s): return bool(s.snapshot("shell.historyOpen"))
def compact(s): return bool(s.snapshot("shell.compact"))


def content(s):
    snap = s.snapshot()
    return json.dumps([snap["shapeDump"], snap["slides"], snap["current"]], sort_keys=True)


def open_menu(s, menu):
    s.click_text(f"menu:{menu}")
    s.wait_for(lambda: f"item:{MENUS[menu][-1]}" in targets(s), 6)


def pick(s, menu, row, settle=1.2):
    open_menu(s, menu)
    s.click_xy(*targets(s)[f"item:{row}"][:2], settle=settle)


def rows(s, name):
    """The rows of the five menus and of Format > Text, in order."""
    for menu, want in MENUS.items():
        open_menu(s, menu)
        t = targets(s)
        s.shot(f"card639m-{name}-{menu}")
        at = [t.get(f"item:{r}") for r in want]
        if check(f"{name}: {menu} has its rows", all(at), [r for r, a in zip(want, at) if not a]):
            check(f"{name}: {menu} is in order", at == sorted(at, key=lambda a: a[1]), at)
        if menu == "Format" and t.get("item:Text"):
            s.click_xy(*t["item:Text"][:2])
            t = targets(s)
            s.shot(f"card639m-{name}-Format-Text")
            check(f"{name}: Format > Text has its rows", all(f"item:{r}" in t for r in TEXT), sorted(t))
        for _ in range(2):
            s.key("Escape", settle=0.4)


def things(s, name):
    """2. Each row opens its own thing."""
    before = s.snapshot("shapeCount")
    pick(s, "Insert", "Table")
    s.shot(f"card639m-{name}-table")
    s.key("Return")
    check(f"{name}: Table puts in a table", s.wait_for(lambda: s.snapshot("shapeCount") == before + 1, 6) and "Table" in s.snapshot("shapeDump"))
    s.hook("edit.undo")
    pick(s, "View", "Show ruler")
    s.shot(f"card639m-{name}-ruler")
    open_menu(s, "View")
    s.shot(f"card639m-{name}-ruler-ticked")
    s.key("Escape")
    pick(s, "File", "Version history")
    check(f"{name}: Version history opens", s.wait_for(lambda: history(s), 8))
    s.shot(f"card639m-{name}-history")
    s.key("Escape")
    s.need(s.wait_for(lambda: not history(s), 6), "version history closes")
    pick(s, "File", "Open", settle=3)
    check(f"{name}: Open leads to the files", s.wait_for(lambda: "/slides/" not in s.pg.url or "file=" not in s.pg.url, 10), s.pg.url)


def listen(s):
    s.pg.evaluate("""window.card639 = [];
        addEventListener('keydown', e => setTimeout(() => card639.push([e.key, e.defaultPrevented]), 0), true)""")


def heard(s):
    return [k for k in s.pg.evaluate("window.card639 ? card639.splice(0) : null") or [] if k[0] not in ("Control", "Shift", "Alt")]


def place(s, where):
    """A shape picked, the cursor in its words with some of them selected, or the cursor in the notes."""
    s.hook("slide.new", layout="blank")
    s.hook("shape.insert", preset="rect", rect=[40, 40, 300, 150])
    s.hook("text.set", text="Some words")
    if where == "words":
        s.hook("text.edit")
        s.hook("edit.selectAll")
    if where == "notes":
        if not s.snapshot("notes"):
            s.hook("view.notes")
            time.sleep(0.8)
        size = s.pg.viewport_size or {"width": s.pg.evaluate("innerWidth"), "height": s.pg.evaluate("innerHeight")}
        s.click_xy(size["width"] * 0.55, size["height"] - 60)
    time.sleep(0.5)


def keys(s, name):
    """3. The four keys."""
    listen(s)
    for where in ("shape", "words", "notes"):
        with s.setup(f"the cursor: {where}"):
            place(s, where)
        what = f"{name}: with the cursor in {where}"
        before = content(s)
        heard(s)
        s.key(HISTORY)
        check(f"{what}: Ctrl+Alt+Shift+H opens Version history", s.wait_for(lambda: history(s), 8))
        said = heard(s)
        check(f"{what}: that key is not also the browser's", said and all(p for _, p in said), said)
        s.shot(f"card639m-{name}-{where}-history")
        s.key("Escape")
        s.need(s.wait_for(lambda: not history(s), 6), "version history closes")
        check(f"{what}: it typed nothing", content(s) == before)
        with s.setup(f"the cursor again: {where}"):
            place(s, where)
        before = content(s)
        heard(s)
        s.key(BARS)
        check(f"{what}: Ctrl+Shift+F hides the menus", s.wait_for(lambda: compact(s), 5))
        s.key(BARS)
        check(f"{what}: and shows them", s.wait_for(lambda: not compact(s), 5))
        said = heard(s)
        check(f"{what}: that key is not also the browser's", len(said) == 2 and all(p for _, p in said), said)
        check(f"{what}: it typed nothing", content(s) == before)
        s.key(STRIKE)
        time.sleep(0.6)
        said = heard(s)
        s.shot(f"card639m-{name}-{where}-strike")
        check(f"{what}: Ctrl+Shift+X is not also the browser's", said and all(p for _, p in said), said)
        now = content(s)
        if where == "notes":
            print(f"INFO {what}: Ctrl+Shift+X {'changes the slide' if now != before else 'changes nothing on the slide'}", flush=True)
        else:
            check(f"{what}: Ctrl+Shift+X strikes the words through", now != before and "ingle" in now, re.findall(r"strike: [^,]*", now)[:3])
        check(f"{what}: still the same page", s.pg.evaluate("Array.isArray(window.card639)"))


def not_now(s, name):
    """4. Nothing opens over Share or a show, nor afterwards."""
    s.click_text("bar:share", settle=2.5)
    s.key(HISTORY)
    time.sleep(1)
    check(f"{name}: no history over Share", not history(s))
    s.shot(f"card639m-{name}-over-share")
    for _ in range(3):
        s.key("Escape", settle=0.6)
    check(f"{name}: nor when Share has gone", not history(s))
    s.hook("show.fromStart")
    s.need(s.wait_for(lambda: s.snapshot("showing"), 8), "the show runs")
    s.key(HISTORY)
    time.sleep(0.8)
    check(f"{name}: no history over the show", not history(s))
    for _ in range(3):
        if s.snapshot("showing"):
            s.key("Escape")
    s.need(not s.snapshot("showing"), "the show ended")
    time.sleep(1.5)
    check(f"{name}: nor after the show", not history(s))
    s.key(HISTORY)
    check(f"{name}: control: then the key works", s.wait_for(lambda: history(s), 8))


def open_key(s, name):
    """3b. Ctrl+O, last: it leaves the page."""
    for where in ("shape", "words", "notes"):
        s.open("slides")
        time.sleep(2)
        with s.setup(f"the cursor: {where}"):
            place(s, where)
        url = s.pg.url
        s.key(OPEN, settle=3)
        check(f"{name}: Ctrl+O leads to the files with the cursor in {where}", s.wait_for(lambda: s.pg.url != url, 10), s.pg.url)
        s.shot(f"card639m-{name}-{where}-open")


def viewer(o):
    """5. Who may only look: Version history is grey and its key does nothing."""
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup("a presentation bob may only see"):
            s.sign_in("ada", "adapassword")
            r = s.pg.request.post(s.base + "/api/new?kind=slides&name=" + s.unique("menus") + f"&folder=&token=m{time.time_ns()}")
            s.need(r.status == 201, "a new presentation", r.status)
            fid = r.json()["id"]
            r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "view"}}),
                                  headers={"content-type": "application/json"})
            s.need(r.ok, "shared with bob", r.status)
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup("bob opens it"):
            s.sign_in("bob", "bobspassword")
            s.open("slides", path=f"/slides/?file={fid}&test")
            time.sleep(3)
            s.need(s.snapshot("shell.viewOnly"), "bob may only look")
            if compact(s):  # the account keeps it: a run that was cut off leaves the menus hidden
                s.key(BARS)
                s.need(s.wait_for(lambda: not compact(s), 5), "the menus are shown")
        name = "viewer"
        rows(s, name)
        s.key(HISTORY)
        time.sleep(1.5)
        check(f"{name}: the history key does nothing", not history(s))
        pick(s, "File", "Version history")
        check(f"{name}: nor does its row", not history(s))
        for _ in range(2):
            s.key("Escape")
        s.key(BARS)
        check(f"{name}: Ctrl+Shift+F hides the menus", s.wait_for(lambda: compact(s), 5))
        s.key(BARS)
        check(f"{name}: and shows them", s.wait_for(lambda: not compact(s), 5))
        time.sleep(3)  # until the account has it


def small(s, name):
    """6. A low window: File can be reached to its last row."""
    with s.setup("a low window"):
        s.pg.set_viewport_size({"width": 1200, "height": 600})
        time.sleep(1.5)
    open_menu(s, "File")
    s.shot(f"card639m-{name}-low")
    at = targets(s).get("item:Print")
    check(f"{name}: Print is inside a window of 600 px", at and at[1] < 600, at)
    s.key("Escape")


def pictures(s, app, name):
    for menu in MENUS:
        s.click_text(f"menu:{menu}")
        time.sleep(0.8)
        s.shot(f"card639m-{name}-{menu}")
        s.key("Escape", settle=0.5)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--pictures", action="store_true")
    o = ap.parse_args()
    for theme in ("light", "dark"):
        with Session(o.browser, testn=o.testn, outdir="shots", theme=theme) as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            if o.pictures:
                parts = [(app, lambda s, n, app=app: pictures(s, app, n)) for app in ("docs", "sheets", "slides")]
            else:
                parts = [("slides", p) for p in ([rows, things, keys, not_now, small, open_key] if theme == "light" else [rows])]
            for app, part in parts:
                name = f"{app}-{theme}"
                s.open(app)
                time.sleep(2)
                try:
                    part(s, name)
                except Exception as e:  # one part must not hide the others
                    s.shot(f"card639m-{name}-{getattr(part, '__name__', 'part')}-FAILED")
                    check(f"{name}: {getattr(part, '__name__', 'part')} finished", False, repr(e))
    if not o.pictures:
        viewer(o)
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
