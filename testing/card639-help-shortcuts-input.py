#!/usr/bin/env python3
"""Card 639 with a real mouse and real keys: Docs, Sheets and Slides have the same Help menu and the same Keyboard
shortcuts window. The window opens by the menu and by Ctrl+/, takes what is typed, gives the keys back when it closes,
and never lies on another window.
Run:  card639-help-shortcuts-input.py [--testn N] [--browser chromium|firefox] [--pictures]     Shots: shots/card639-*.png
--pictures only takes the pictures of the menu and the window. Exit 1 on a FAIL, 3 when the run can't judge."""
import argparse, json, os, re, subprocess, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session

NEEDS = {}
SHARED = ["Search the menus", "Keyboard shortcuts", "About Starbase"]
HELP = {"docs": SHARED, "sheets": SHARED[:2] + ["Function list"] + SHARED[2:], "slides": SHARED}
FIND = ("shortcuts:search", "shortcuts: search")  # the second is the old name in Docs
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:300], flush=True)
    if not ok:
        failed.append(name)
    return ok


class App:
    def __init__(self, s, app, name):
        self.s, self.app, self.name = s, app, name

    def targets(self):
        return self.s.snapshot("targets") or {}

    def is_open(self):
        t = self.targets()
        return any(n in t for n in FIND)

    def shown(self, want=True, secs=6):
        return bool(self.s.wait_for(lambda: self.is_open() == want, secs))

    def type(self, text):
        subprocess.run(["xdotool", "type", "--delay", "50", text], check=True)
        time.sleep(0.6)

    def content(self):
        """What the file holds, as far as a stray key could change it."""
        snap = self.s.snapshot()
        if self.app == "docs":
            return snap["text"].strip()
        if self.app == "sheets":
            return json.dumps([snap["cell"], snap.get("grid")], sort_keys=True)
        return json.dumps([snap["shapeDump"], snap["slides"], snap["current"]], sort_keys=True)

    def searching(self):
        find = {"docs": "shell.dialogs.cmdsearch"}.get(self.app, "cmdsearch")
        return bool((self.s.snapshot(find) or {}).get("open"))

    def row_spot(self, name):
        """Where the open menu's row is; rows are known by their label or by their name behind a prefix."""
        t = self.targets()
        for k in [name, *sorted(k for k in t if k.endswith(":" + name) or k.startswith(name))]:
            if k in t:
                return t[k][:2]
        return None

    def help(self):
        self.s.click_text("menu:Help")
        self.s.wait_for(lambda: self.row_spot("About Starbase"), 6)

    def pick(self, name):
        self.help()
        spot = self.row_spot(name)
        if not check(f"{self.name}: Help has {name}", spot):
            self.s.key("Escape")
            return False
        self.s.click_xy(*spot)
        return True

    def close(self):
        for _ in range(3):
            if not self.is_open() and not self.searching():
                return
            self.s.key("Escape")


def rows(a):
    """1. The rows stand in the shared order, and each does its own thing."""
    a.help()
    a.s.shot(f"card639-{a.name}-help")
    spots = [(n, a.row_spot(n)) for n in HELP[a.app]]
    if check(f"{a.name}: Help has its rows", all(p for _, p in spots), spots):
        down = [p[1] for _, p in spots]
        check(f"{a.name}: in the shared order", down == sorted(down), spots)
    a.s.key("Escape")
    if a.pick("Search the menus"):
        check(f"{a.name}: the row opens the search", a.s.wait_for(a.searching, 6))
        a.close()
    if a.pick("About Starbase"):
        check(f"{a.name}: the row opens About", a.s.wait_for(lambda: "about:close" in a.targets(), 6))
        a.s.key("ctrl+slash")
        check(f"{a.name}: Ctrl+/ opens nothing over About", a.shown(False, 1) and not a.is_open())
        a.s.key("Escape")
        time.sleep(0.6)
        check(f"{a.name}: nor when About has gone", not a.is_open())
        a.close()


def begin(a):
    """Something is being written, or a shape is picked."""
    s = a.s
    if a.app == "docs":
        s.click_xy(640, 420)
        a.type("Kept")
    elif a.app == "sheets":
        s.hook("selection.set", range="D4")
        a.type("Kept")
    else:
        s.hook("shape.insert", preset="rect", rect=[40, 40, 200, 120])
        time.sleep(0.8)
        s.need(s.snapshot("shapeCount"), "a shape on the slide")


def after(a, what, before):
    """What is typed at once after the window closed lands where the cursor was."""
    if a.app == "docs":
        a.type("on")
        now = a.content()
        check(f"{a.name}: {what}: typing goes on in the text", now == before + "on", now)
        a.s.key("BackSpace", settle=0.2)
        a.s.key("BackSpace")
    elif a.app == "slides":
        a.s.key("Right")
        now = a.content()
        check(f"{a.name}: {what}: the arrow key moves the shape", now != before)
        a.s.key("Left")


def window(a):
    s = a.s
    with s.setup("begin"):
        begin(a)
    before = a.content()
    s.key("ctrl+slash")
    if not check(f"{a.name}: Ctrl+/ opens the window", a.shown()):
        return
    time.sleep(0.5)
    s.shot(f"card639-{a.name}-window")
    size = lambda: a.targets().get("shortcuts:close")
    foot = size()
    check(f"{a.name}: the window has the shared parts", all(f"shortcuts:{n}" in a.targets() for n in ("list", "close", "close-x")))
    a.type("ctrl b")
    s.shot(f"card639-{a.name}-ctrl-b")
    check(f"{a.name}: the same height while searching", foot and size() == foot, (foot, size()))
    a.type("qqq")
    s.shot(f"card639-{a.name}-nothing-found")
    check(f"{a.name}: the same height with nothing found", foot and size() == foot, (foot, size()))
    if "shortcuts:list" in a.targets():  # a click on the list, then typing: still the search box's
        s.click_text("shortcuts:list")
        a.type("zz")
    for k in ("Delete", "Return", "ctrl+x"):
        s.key(k, settle=0.3)
    check(f"{a.name}: the file got none of it", a.content() == before, a.content())
    check(f"{a.name}: the window is still there", a.is_open())
    for way in ("Escape", "shortcuts:close", "shortcuts:close-x"):
        if not a.is_open():
            s.key("ctrl+slash")
            a.shown()
        if way == "Escape":
            s.key(way, settle=0.2)
        elif way in a.targets():
            s.click_text(way, settle=0.2)
        gone = a.shown(False)
        if check(f"{a.name}: {way} closes it", gone):
            after(a, way, before)
        a.close()
    if a.app == "sheets":  # the cell was open all the time
        s.key("ctrl+slash")
        a.shown()
        s.key("Escape", settle=0)
        subprocess.run(["xdotool", "type", "--delay", "0", "atonce"], check=True)
        a.type("on")
        s.key("Return")
        s.hook("selection.set", range="D4")
        time.sleep(0.5)
        check(f"{a.name}: the open cell goes on", s.snapshot("cell.input") == "Keptatonceon", s.snapshot("cell"))
    if a.pick("Keyboard shortcuts"):
        check(f"{a.name}: the row opens the window", a.shown())
        s.key("Escape", settle=0)
        if a.app == "docs":
            subprocess.run(["xdotool", "type", "--delay", "0", "at once"], check=True)
        a.shown(False)
        time.sleep(0.6)
        if a.app == "docs":  # opened from the menu, nothing had the keyboard: the text gets it all the same
            now = a.content()
            check(f"{a.name}: typed at once after a window from the menu: in the text", now == before + "at once", now)


def over(a):
    """6. Nothing opens over a window of the engine or over Share."""
    s = a.s
    ways = ["share"] + (["engine"] if a.app != "docs" else [])
    for way in ways:
        if way == "share":
            if "bar:share" not in a.targets():
                print(f"  (no Share button in {a.name})", flush=True)
                continue
            s.click_text("bar:share", settle=2.5)
        elif a.app == "sheets":
            if not a.pick("Function list"):
                continue
        else:
            s.hook("app.dialog", id="table")
        time.sleep(1)
        s.key("ctrl+slash")
        time.sleep(0.8)
        s.shot(f"card639-{a.name}-over-{way}")
        check(f"{a.name}: Ctrl+/ opens nothing over {way}", not a.is_open())
        s.key("Escape")
        time.sleep(0.8)
        check(f"{a.name}: nor when {way} has gone", not a.is_open())
        a.close()
        s.key("Escape")


def show(a):
    """7. In a show neither key opens anything, nor afterwards."""
    s = a.s
    s.hook("show.fromStart")
    s.need(s.wait_for(lambda: s.snapshot("showing"), 8), "the show runs")
    for k in ("ctrl+slash", "alt+slash"):
        s.key(k)
    check(f"{a.name}: nothing over the show", not a.is_open() and not a.searching())
    for _ in range(3):
        if s.snapshot("showing"):
            s.key("Escape")
    s.need(not s.snapshot("showing"), "the show ended")
    time.sleep(1)
    check(f"{a.name}: nor after the show", not a.is_open() and not a.searching())


# Slides' listed keys: the key for the page, and what is picked before it ("both", "back", "front", "group").
SLIDE_KEYS = [
    ("ctrl+m", "both"), ("ctrl+b", "both"), ("ctrl+i", "both"), ("ctrl+u", "both"), ("ctrl+shift+period", "both"),
    ("ctrl+shift+comma", "both"), ("ctrl+shift+l", "both"), ("ctrl+shift+e", "both"), ("ctrl+shift+r", "both"),
    ("ctrl+shift+j", "both"), ("ctrl+space", "both"), ("ctrl+shift+Up", "back"), ("ctrl+Up", "back"), ("ctrl+Down", "front"),
    ("ctrl+shift+Down", "front"), ("ctrl+g", "both"), ("ctrl+shift+g", "group"), ("ctrl+d", "both"),
]


def behind(a):
    """8. No key reaches the slides behind the Print page or Share; the keys work again when it has gone."""
    s = a.s
    ids = []
    for x in (40, 90):
        s.hook("shape.insert", preset="rect", rect=[x, 40, 200, 120])
        ids.append(int(re.findall(r"ShapeId\((\d+)\)", s.snapshot("shapeDump"))[-1]))
    for way in ("Print", "Share"):
        s.hook("edit.select", ids=ids)
        time.sleep(0.4)
        before = a.content()
        if way == "Print":
            s.key("ctrl+p")
        else:
            s.click_text("bar:share", settle=2.5)
            if not check(f"{a.name}: Share is open", "share:close" in a.targets() or any(n.startswith("share:") for n in a.targets()), sorted(a.targets())[:40]):
                continue
        time.sleep(1.5)
        s.shot(f"card639-{a.name}-behind-{way}")
        for k in ("ctrl+m", "ctrl+g", "ctrl+shift+l", "ctrl+d", "Delete"):
            s.key(k, settle=0.4)
        a.type("z")
        check(f"{a.name}: no key reaches the slides behind {way}", a.content() == before)
        for _ in range(3):  # a box in the window may take the first one
            s.key("Escape", settle=0.5)
        s.hook("edit.select", ids=ids)
        time.sleep(0.4)
        before = a.content()
        s.key("ctrl+m")
        time.sleep(0.6)
        check(f"{a.name}: Ctrl+M works after {way}", a.content() != before)
        s.hook("edit.undo")
        time.sleep(0.6)


def docs_windows(a):
    """9. What is typed at once after a window of Docs closes is all in the text, and nothing typed for the window is."""
    s = a.s
    with s.setup("begin"):
        begin(a)
    want = a.content()
    for menu, row in (("File", "Settings"), ("File", "Page setup"), ("Insert", "Emoji"), ("Help", "About Starbase")):
        s.click_text(f"menu:{menu}")
        s.wait_for(lambda: a.row_spot(row), 6)
        spot = a.row_spot(row)
        if not check(f"{a.name}: {menu} has {row}", spot):
            s.key("Escape")
            continue
        s.click_xy(*spot)
        time.sleep(1.2)
        s.shot(f"card639-{a.name}-{row.replace(' ', '-')}")
        s.key("ctrl+b", settle=0.2)
        check(f"{a.name}: {row}: the text is as it was", a.content() == want, a.content())
        s.key("Escape", settle=0)
        subprocess.run(["xdotool", "type", "--delay", "0", "atonce"], check=True)
        time.sleep(1)
        want += "atonce"
        now = a.content()
        check(f"{a.name}: typed at once after {row}: in the text", now == want, now)
        want = now


def slide_keys(a):
    """The keys the window names for Slides reach the slides, and the browser doesn't take them."""
    s = a.s
    if a.app != "slides":
        return
    s.pg.evaluate("""window.card639 = [];
        addEventListener('keydown', e => setTimeout(() => card639.push([e.key, e.defaultPrevented]), 0), true)""")
    align = {"ctrl+shift+l": "format.alignRight"}
    for key, picked in SLIDE_KEYS:
        s.hook("slide.new", layout="blank")
        ids = []
        for x in (40, 90):
            s.hook("shape.insert", preset="rect", rect=[x, 40, 200, 120])
            s.hook("text.set", text="Some words")
            ids.append(int(re.findall(r"ShapeId\((\d+)\)", s.snapshot("shapeDump"))[-1]))
        s.hook("edit.select", ids={"back": ids[:1], "front": ids[1:]}.get(picked, ids))
        if picked == "group":
            s.hook("arrange.group")
        if key == "ctrl+space":
            s.hook("format.bold", on=True)
        s.hook(align.get(key, "format.alignLeft"))
        time.sleep(0.4)
        if key in ("ctrl+shift+e", "ctrl+m"):
            s.shot(f"card639-{a.name}-{key.replace('+', '-')}-before")
        before = a.content()
        s.key(key)
        time.sleep(0.6)
        if not check(f"{a.name}: {key} is still the same page", s.pg.evaluate("Array.isArray(window.card639)")):
            return
        check(f"{a.name}: {key} does something", a.content() != before)
        heard = [k for k in s.pg.evaluate("card639.splice(0)") if k[0] not in ("Control", "Shift")]
        check(f"{a.name}: {key} is not also the browser's", heard and all(k[1] for k in heard), heard)


def viewer(browser, testn):
    """7. Who may only look at a presentation can look the keys up."""
    with Session(browser, testn=testn, outdir="shots") as s:
        with s.setup("a presentation bob may only see"):
            s.sign_in("ada", "adapassword")
            r = s.pg.request.post(s.base + "/api/new?kind=slides&name=" + s.unique("keys") + f"&folder=&token=k{time.time_ns()}")
            s.need(r.status == 201, "a new presentation", r.status)
            fid = r.json()["id"]
            r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": "view"}}),
                                  headers={"content-type": "application/json"})
            s.need(r.ok, "shared with bob", r.status)
    with Session(browser, testn=testn, outdir="shots") as s:
        with s.setup("bob opens it"):
            s.sign_in("bob", "bobspassword")
            s.open("slides", path=f"/slides/?file={fid}&test")
            time.sleep(3)
        a = App(s, "slides", "slides-viewer")
        s.key("ctrl+slash")
        check(f"{a.name}: Ctrl+/ opens the window", a.shown())
        s.shot("card639-slides-viewer")
        a.close()
        if a.pick("Keyboard shortcuts"):
            check(f"{a.name}: the row opens the window", a.shown())


def pictures(a):
    a.help()
    a.s.shot(f"card639-{a.name}-help")
    a.s.key("Escape")
    a.pick("Keyboard shortcuts")
    a.shown()
    time.sleep(0.5)
    a.s.shot(f"card639-{a.name}-window")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--pictures", action="store_true")
    ap.add_argument("--keys", action="store_true", help="only the keys of Slides, in the light look")
    o = ap.parse_args()
    for theme in ("light",) if o.keys else ("light", "dark"):
        with Session(o.browser, testn=o.testn, outdir="shots", theme=theme) as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            for app in ("slides",) if o.keys else ("docs", "sheets", "slides"):
                a = App(s, app, f"{app}-{theme}")
                parts = [slide_keys] if o.keys else [pictures] if o.pictures else [rows, window] + ([over] + ([behind, slide_keys, show] if app == "slides" else [docs_windows] if app == "docs" else []) if theme == "light" else [])
                for part in parts:
                    s.open(app)
                    time.sleep(2)
                    try:
                        part(a)
                    except Exception as e:  # one part must not hide the others
                        s.shot(f"card639-{a.name}-{part.__name__}-FAILED")
                        check(f"{a.name}: {part.__name__} finished", False, repr(e))
    if not (o.pictures or o.keys):
        viewer(o.browser, o.testn)
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
