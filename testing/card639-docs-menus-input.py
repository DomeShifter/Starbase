#!/usr/bin/env python3
"""Card 639 with a real mouse and real keys: Docs' File, Edit, View, Insert, Format and Help are the shared menus. Their
rows stand in the shared order; File > Share opens Share; Rename by the menu search shows hidden menus; each row that
opens a window opens its own, by the menu and by the search; somebody who may only view gets Share, Rename and Move to
bin grey, and a click on them does nothing.
Run:  card639-docs-menus-input.py [--testn N] [--browser chromium|firefox] [--pictures] [--others]
      Shots: shots/card639d-*.png. --pictures takes every menu and sub-menu. Exit 1 on a FAIL, 3 = can't judge."""
import argparse, json, os, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session

NEEDS = {}
MENUS = {
    "File": ["New document", "Open", "Make a copy", "Save as template", "Share", "Download", "Rename", "Move to bin", "Version history",
             "Document details", "Settings", "Page setup", "Print"],
    "Edit": ["Undo", "Redo", "Cut", "Copy", "Paste", "Paste without formatting", "Select all", "Find and replace"],
    "View": ["Mode", "Print layout", "Show ruler", "Show outline", "Comments options", "Show details bar", "Show non-printing characters",
             "Page colour in dark mode...", "Zoom in", "Zoom out", "Fit page width", "Pages side by side", "Show the menus", "Full screen"],
    "Insert": ["Image", "Table", "Chart", "Drawing", "Emoji", "Date", "Link", "Comment", "Special characters", "Horizontal line", "Break",
               "Headers and footers", "Page numbers", "Footnote", "Equation", "Bookmark", "Table of contents"],
    "Format": ["Text", "Paragraph styles", "Align and indent", "Line and paragraph spacing", "Columns", "Bullets and numbering", "Table",
               "Image", "Borders and shading", "Page border", "Clear formatting"],
    "Help": ["Search the menus", "Keyboard shortcuts", "About Starbase"],
}
SUBS = {"File": ["Download", "Version history"], "View": ["Mode", "Comments options", "Pages side by side"],
        "Insert": ["Table", "Chart", "Drawing", "Break", "Headers and footers", "Page numbers", "Table of contents"],
        "Format": ["Text", "Paragraph styles", "Align and indent", "Line and paragraph spacing", "Columns", "Bullets and numbering", "Table", "Image"]}
# Menu, row, what the search is asked, where the page says that its window is open, and how often Escape shuts it.
WINDOWS = [("File", "Document details", "document details", "details"), ("File", "Settings", "settings", "dialogs.settings"),
           ("File", "Page setup", "page setup", "dialogs.pageSetup"), ("Format", "Borders and shading", "borders and shading", "dialogs.borders"),
           ("Format", "Page border", "page border", "dialogs.borders"), ("Help", "Keyboard shortcuts", "keyboard shortcuts", "dialogs.shortcuts"),
           ("Tools", "AutoCorrect…", "autocorrect", "dialogs.settings"), ("View", "Page colour in dark mode...", "page colour", "dialogs.settings"),
           ("File", "Share", "share", "dialogs.share")]
HISTORY, BARS = "ctrl+alt+shift+h", "ctrl+shift+f"
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:300], flush=True)
    if not ok:
        failed.append(name)
    return ok


def shell(s, what): return s.snapshot("shell." + what)
def targets(s): return s.snapshot("targets") or {}
def compact(s): return bool(shell(s, "compact"))
def history(s): return bool(shell(s, "dialogs.versionHistory"))
def is_open(s, where):
    v = shell(s, where)
    return bool(v.get("open", True)) if isinstance(v, dict) else bool(v)


def open_menu(s, menu, last=None):
    s.click_text(f"menu:{menu}")
    s.wait_for(lambda: (last or MENUS[menu][-1]) in targets(s), 6)
    time.sleep(0.3)


def shut(s, times=2):
    for _ in range(times):
        s.key("Escape", settle=0.4)


def pick(s, menu, row, settle=1.2):
    open_menu(s, menu, row)
    at = targets(s).get(row)
    if not at:
        shut(s)
        return False
    s.click_xy(*at[:2], settle=settle)
    return True


def rows(s, name):
    for menu, want in MENUS.items():
        open_menu(s, menu)
        t = targets(s)
        s.shot(f"card639d-{name}-{menu}")
        at = [t.get(r) for r in want]
        if check(f"{name}: {menu} has its rows", all(at), [r for r, a in zip(want, at) if not a]):
            check(f"{name}: {menu} is in order", at == sorted(at, key=lambda a: a[1]), [r for _, r in sorted(zip([a[1] for a in at], want))])
        shut(s)


def type_on_the_page(s, words):
    x, y = s.snapshot("shell.pageRects")[0][:2]
    s.click_xy(x + 200, y + 130)
    s.pg.keyboard.type(words, delay=30)
    s.need(s.wait_for(lambda: words in (s.snapshot("text") or ""), 8), "the page takes the words")


def search(s, words):
    s.key("alt+slash")
    s.need(s.wait_for(lambda: shell(s, "cmdsearch.open"), 6), "the menu search opens")
    s.pg.keyboard.type(words, delay=40)
    time.sleep(0.7)
    s.key("Return", settle=1.2)


def windows(s, name):
    """Each window by its row and by the search; and the page's words stay as they were."""
    type_on_the_page(s, "Kept words")
    text = s.snapshot("text")
    for menu, row, words, where in WINDOWS:
        ways = [("the menu", lambda: pick(s, menu, row)), ("the search", lambda: search(s, words))]
        for way, go in ways:
            s.need(not is_open(s, where), f"{row} is shut")
            there = go()
            others = [w for _, _, _, w in WINDOWS if w != where and is_open(s, w)]
            check(f"{name}: {row} by {way} opens its window alone", there is not False and s.wait_for(lambda: is_open(s, where), 6) and not others, others)
            s.shot(f"card639d-{name}-{row.split()[0]}-{way.split()[-1]}")
            for _ in range(4):
                if is_open(s, where):
                    s.key("Escape", settle=0.7)
            if not check(f"{name}: {row} by {way}: Escape shuts it", not is_open(s, where)):
                return
    check(f"{name}: the page's words stayed", s.snapshot("text") == text, s.snapshot("text"))
    s.pg.keyboard.type("!")
    check(f"{name}: and typing goes on", s.wait_for(lambda: len(s.snapshot("text")) == len(text) + 1, 5), s.snapshot("text"))


def things(s, name):
    if check(f"{name}: Rename is there", pick(s, "File", "Rename")):
        s.pg.keyboard.type("Letter 639")
        s.key("Return")
        check(f"{name}: Rename takes the new name", s.wait_for(lambda: "Letter 639" in str(shell(s, "title")), 8), shell(s, "title"))
    s.key(BARS)
    s.need(s.wait_for(lambda: compact(s), 5), "the menus are hidden")
    s.click_xy(640, 500)  # Firefox: after Ctrl+Shift+F the keys open nothing until the page is clicked (main too)
    time.sleep(0.5)
    search(s, "rename")
    s.shot(f"card639d-{name}-rename-hidden")
    s.pg.keyboard.type("Hidden 639")
    s.key("Return")
    check(f"{name}: Rename by the search shows the menus and takes the name",
          s.wait_for(lambda: "Hidden 639" in str(shell(s, "title")) and not compact(s), 8), [shell(s, "title"), compact(s)])
    if compact(s):
        s.key(BARS)
    shut(s)
    before = compact(s)
    s.need(pick(s, "View", "Show the menus"), "Show the menus is there")
    check(f"{name}: Show the menus hides them", s.wait_for(lambda: compact(s) != before, 5))
    s.key(BARS)
    check(f"{name}: and its key shows them", s.wait_for(lambda: compact(s) == before, 5))
    s.click_xy(640, 500)  # as above
    time.sleep(0.5)
    s.key(HISTORY)
    check(f"{name}: Ctrl+Alt+Shift+H opens Version history", s.wait_for(lambda: history(s), 8))
    s.shot(f"card639d-{name}-history")


def new_file(s):
    r = s.pg.request.post(s.base + "/api/new?kind=doc&name=" + s.unique("menus") + f"&folder=&token=m{time.time_ns()}")
    s.need(r.status == 201, "a new document", r.status)
    return r.json()["id"]


def others(o, role):
    """Bob, who may only view, or only comment."""
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup(f"a document of ada's that bob may {role}"):
            s.sign_in("ada", "adapassword")
            fid = new_file(s)
            r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers={"content-type": "application/json"})
            s.need(r.ok, "shared with bob", r.status)
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup("bob opens it"):
            s.sign_in("bob", "bobspassword")
            s.open("docs", path=f"/docs/?file={fid}&test")
            time.sleep(3)
            s.need(s.wait_for(lambda: shell(s, "viewOnly" if role == "view" else "commentOnly"), 15), f"bob may only {role}")
            if compact(s):
                s.key(BARS)
        name = f"bob-{role}"
        rows(s, name)
        title, text = shell(s, "title"), s.snapshot("text")
        for row in ("Share", "Rename", "Move to bin", "Page setup"):
            there = pick(s, "File", row, settle=1.5)
            s.pg.keyboard.type("zz")
            now = [is_open(s, "dialogs.share"), shell(s, "renaming"), is_open(s, "dialogs.pageSetup")]
            check(f"{name}: {row} does nothing", there and f"file={fid}" in s.pg.url and not any(now), [there, s.pg.url, now])
            shut(s, 3)
        s.key(BARS)
        s.need(s.wait_for(lambda: compact(s), 5), "the menus are hidden")
        x, y = s.snapshot("shell.pageRects")[0][:2]
        s.click_xy(x + 200, y + 130)  # Firefox: after the clicks on grey rows Alt+/ opened nothing (main too)
        search(s, "rename")
        check(f"{name}: the search's Rename does nothing", not shell(s, "renaming") and compact(s), [shell(s, "renaming"), compact(s)])
        shut(s, 3)
        s.key(BARS)
        time.sleep(2)
        check(f"{name}: no box for the name comes with the menus", not shell(s, "renaming"), shell(s, "renaming"))
        check(f"{name}: name and words stayed", shell(s, "title") == title and s.snapshot("text") == text, [shell(s, "title"), s.snapshot("text")])


def pictures(s, name):
    for menu in MENUS:
        open_menu(s, menu)
        s.shot(f"card639dp-{name}-{menu}")
        for sub in SUBS.get(menu, []):
            s.click_xy(*targets(s)[sub][:2], settle=0.7)
            s.shot(f"card639dp-{name}-{menu}-{sub.replace(' ', '')}")
        shut(s, 3)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--pictures", action="store_true")
    ap.add_argument("--others", action="store_true", help="only the person who may view or comment")
    o = ap.parse_args()
    for theme in () if o.others else ("light", "dark"):
        with Session(o.browser, testn=o.testn, outdir="shots", theme=theme) as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
            for part in [pictures] if o.pictures else [rows, windows, things] if theme == "light" else [rows]:
                try:
                    with s.setup("a new document"):
                        s.open("docs", path=f"/docs/?file={new_file(s)}&test")
                        time.sleep(3)
                        if compact(s):  # the account keeps it: a run that was cut off leaves the menus hidden
                            s.key(BARS)
                            s.need(s.wait_for(lambda: not compact(s), 5), "the menus are shown")
                    part(s, theme)
                except Exception as e:  # one part must not hide the others
                    s.shot(f"card639d-{theme}-{part.__name__}-FAILED")
                    check(f"{theme}: {part.__name__} finished", False, repr(e))
    if not o.pictures:
        for role in ("view", "comment"):
            others(o, role)
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
