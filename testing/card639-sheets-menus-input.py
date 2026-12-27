#!/usr/bin/env python3
"""Card 639 with a real mouse and real keys: Sheets' File, Edit, View, Insert and Format are the shared menus. Their rows
stand in the shared order; Share, Rename and Select all do their thing; Version history has its key; a viewer's Share,
Rename and Move to bin are grey. After Move to bin in Sheets and in Docs, Drive says so and one click takes it back.
In Slides, Ctrl+Alt+M opens the comment window and is not also the browser's.
Run:  card639-sheets-menus-input.py [--testn N] [--browser chromium|firefox] [--pictures]
      Shots: shots/card639s-*.png. --pictures takes every menu and sub-menu at 1200 and 1440. Exit 1 on a FAIL, 3 = can't judge."""
import argparse, itertools, json, os, sys, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session

NEEDS = {}
MENUS = {
    "File": ["New spreadsheet", "Open", "Import", "Make a copy", "Share", "submenu:Download", "Rename", "Move to bin",
             "Version history", "Details", "Settings", "Print"],
    "Edit": ["Undo", "Redo", "Cut", "Copy", "Paste", "submenu:Paste special", "Select all", "submenu:Move", "submenu:Delete",
             "Find and replace"],
    "View": ["submenu:Show", "submenu:Freeze", "submenu:Group", "Protected ranges", "submenu:Hidden sheets", "submenu:Zoom",
             "Show the menus", "Full screen"],
    "Insert": ["submenu:Cells", "submenu:Rows", "submenu:Columns", "Sheet", "submenu:Image", "Chart", "Pivot table", "Sparkline",
               "Link", "Comment", "Note", "submenu:Function", "Tick box", "Drop-down"],
    "Format": ["submenu:Number", "submenu:Text", "submenu:Alignment", "submenu:Wrapping", "submenu:Rotation",
               "submenu:Font size", "submenu:Merge cells", "Convert to table", "Conditional formatting",
               "Alternating colours", "submenu:Clear formatting"],
}
MENUS["Format"][-1] = "Clear formatting"
HISTORY, BARS = "ctrl+alt+shift+h", "ctrl+shift+f"
failed, count = [], itertools.count(1)


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, str(detail)[:300], flush=True)
    if not ok:
        failed.append(name)
    return ok


def targets(s): return s.snapshot("targets") or {}
def history(s): return bool((s.snapshot("history") or {}).get("open"))
def compact(s): return bool(s.snapshot("compact"))
def note(s):
    """Drive's own message, and whether Undo is on it."""
    return {"text": (s.snapshot("home") or {}).get("note"), "undo": "message:undo" in targets(s), "over it": s.snapshot("message_bar")}


def keep_test(s):
    """Move to bin goes to Drive by itself, without &test: every page gets its test hook."""
    def go(r):
        u = r.request.url
        if r.request.resource_type == "document" and "test" not in u.partition("?")[2].split("&"):
            return r.fulfill(status=302, headers={"location": u + ("&" if "?" in u else "?") + "test"})
        r.continue_()
    s.pg.route("**/*", go)


def open_menu(s, menu, last=None):
    s.click_text(f"menu:{menu}")
    s.wait_for(lambda: (last or MENUS[menu][-1]) in targets(s), 6)


def pick(s, menu, row, settle=1.2):
    open_menu(s, menu)
    at = targets(s).get(row)
    if not at:
        for _ in range(2):
            s.key("Escape", settle=0.4)
        return False
    s.click_xy(*at[:2], settle=settle)
    return True


def rows(s, name):
    for menu, want in MENUS.items():
        open_menu(s, menu)
        t = targets(s)
        s.shot(f"card639s-{name}-{menu}")
        at = [t.get(r) for r in want]
        if check(f"{name}: {menu} has its rows", all(at), [r for r, a in zip(want, at) if not a]):
            check(f"{name}: {menu} is in order", at == sorted(at, key=lambda a: a[1]), at)
        for _ in range(2):
            s.key("Escape", settle=0.4)


def listen(s):
    s.pg.evaluate("""window.card639 = [];
        addEventListener('keydown', e => setTimeout(() => card639.push([e.key, e.defaultPrevented]), 0), true)""")


def heard(s):
    return [k for k in s.pg.evaluate("window.card639 ? card639.splice(0) : null") or [] if k[0] not in ("Control", "Shift", "Alt", "AltGraph")]


def things(s, name):
    """Each new row does its own thing."""
    old = s.snapshot("file")
    if check(f"{name}: Rename is there", pick(s, "File", "Rename")):
        s.pg.keyboard.type("Budget 639")
        s.shot(f"card639s-{name}-rename")
        s.key("Return")
        check(f"{name}: Rename takes the new name", s.wait_for(lambda: "Budget 639" in str(s.snapshot("file")), 6), [old, s.snapshot("file")])
    s.key(BARS)
    s.need(s.wait_for(lambda: compact(s), 5), "the menus are hidden")
    s.key("alt+slash")
    s.pg.keyboard.type("rename", delay=40)
    time.sleep(0.6)
    s.shot(f"card639s-{name}-search")
    s.key("Return", settle=1.2)
    s.pg.keyboard.type("Hidden 639")
    s.key("Return")
    check(f"{name}: Rename by the search shows the menus and the name", s.wait_for(lambda: str(s.snapshot("file")).removesuffix(".xlsx") == "Hidden 639" and not compact(s), 6),
          [s.snapshot("file"), compact(s)])
    if compact(s):
        s.key(BARS)
    for _ in range(2):
        s.key("Escape", settle=0.4)
    s.hook("cell.set", cell="B2", input="1")
    s.hook("cell.set", cell="C3", input="2")
    s.hook("selection.set", range="B2")
    if check(f"{name}: Select all is there", pick(s, "Edit", "Select all")):
        check(f"{name}: Select all picks the filled cells", s.wait_for(lambda: s.snapshot("selection") == "B2:C3", 5), s.snapshot("selection"))
    if check(f"{name}: Share is there", pick(s, "File", "Share", settle=2.5)):
        check(f"{name}: Share opens", s.wait_for(lambda: s.snapshot("share"), 8))
        s.shot(f"card639s-{name}-share")
        s.key(HISTORY)
        time.sleep(1)
        check(f"{name}: no history over Share", not history(s))
        for _ in range(3):
            s.key("Escape", settle=0.6)
        check(f"{name}: nor when Share has gone", not history(s))


def close_history(s):
    s.key("Escape")
    s.need(s.wait_for(lambda: not history(s), 8), "version history closes")


def keys(s, name):
    """The history key: with a cell picked, and while a cell is being typed in."""
    listen(s)
    s.hook("selection.set", range="E5")
    x, y = s.snapshot("activeXY")
    s.click_xy(x, y)
    heard(s)
    s.key(HISTORY)
    if check(f"{name}: Ctrl+Alt+Shift+H opens Version history", s.wait_for(lambda: history(s), 8)):
        s.shot(f"card639s-{name}-history")
        close_history(s)
    said = [k for k in heard(s) if k[0] == "H"]
    check(f"{name}: that key is not also the browser's", len(s.pg.context.pages) == 1 and said and all(p for _, p in said), said)
    s.click_xy(x, y)
    s.pg.keyboard.type("half a wor")
    s.key(HISTORY)
    if check(f"{name}: also while a cell is typed in", s.wait_for(lambda: history(s), 8)):
        close_history(s)
    s.pg.keyboard.type("d")
    s.key("Return")
    s.hook("selection.set", range="E5")
    time.sleep(0.5)
    got = (s.snapshot("cell") or {}).get("input")
    check(f"{name}: the words in the cell stay", got == "half a word", got)
    before = compact(s)
    s.key(BARS)
    check(f"{name}: Ctrl+Shift+F hides the menus", s.wait_for(lambda: compact(s) != before, 5))
    s.key(BARS)
    check(f"{name}: and shows them", s.wait_for(lambda: compact(s) == before, 5))


def after_history(s, name):
    """The box that was typed in has the keyboard again after version history, and the cell under it keeps what it held."""
    ways = [("a comment", lambda: s.key("ctrl+alt+m")), ("a note", lambda: s.key("shift+F2")), ("the Find bar", lambda: s.key("ctrl+f")),
            ("the file name", lambda: pick(s, "File", "Rename"))]
    where = {"a comment": "F9", "a note": "F12", "the Find bar": "F15", "the file name": "F18"}
    for what, go in ways:
        at = where[what]
        s.hook("cell.set", cell=at, input="keep")
        s.hook("selection.set", range=at)
        s.click_xy(*s.snapshot("activeXY"))
        go()
        time.sleep(1)
        s.pg.keyboard.type("abc", delay=60)
        s.key(HISTORY)
        s.need(s.wait_for(lambda: history(s), 8), "history opens")
        close_history(s)
        s.pg.keyboard.type("xyz", delay=60)
        time.sleep(0.5)
        s.shot(f"card639s-{name}-after-history-{what.split()[-1]}")
        cell, typing = s.snapshot("cell") or {}, (s.snapshot("typing") or {}).get("text")
        check(f"{name}: after history nothing is typed over the cell under {what}", cell.get("input") == "keep" and not typing, [cell, typing])
        # Cut everything in the box that has the keyboard, and paste it in a cell: what it held.
        s.key("ctrl+a")
        s.key("ctrl+x")
        for _ in range(3):
            s.key("Escape", settle=0.5)
        s.hook("selection.set", range="H20")
        s.click_xy(*s.snapshot("activeXY"))
        s.key("ctrl+v", settle=1)
        s.key("Return")
        s.hook("selection.set", range="H20")
        time.sleep(0.5)
        got = (s.snapshot("cell") or {}).get("input")
        check(f"{name}: after history typing goes on in {what}", got == "abcxyz", got)
        s.hook("cell.set", cell="H20", input="")


def half_formula(s, name):
    """Half a formula in the open cell, then a row or its key: it stays as it is, and nobody gets an error in the cell."""
    ways = [("Share", lambda: pick(s, "File", "Share", settle=2)), ("Select all", lambda: pick(s, "Edit", "Select all")),
            ("Version history", lambda: pick(s, "File", "Version history", settle=2)), ("the history key", lambda: s.key(HISTORY, settle=2)),
            ("Rename", lambda: pick(s, "File", "Rename"))]
    for what, go in ways:
        s.hook("cell.set", cell="D7", input="")
        s.hook("selection.set", range="D7")
        s.click_xy(*s.snapshot("activeXY"))
        s.pg.keyboard.type("=A1*")
        s.need(s.wait_for(lambda: (s.snapshot("typing") or {}).get("text") == "=A1*", 5), "half a formula is open", s.snapshot("typing"))
        there = go()
        s.shot(f"card639s-{name}-half-{what.replace(' ', '')}")
        left = (s.snapshot("typing") or {}).get("text")
        check(f"{name}: {what}: the half formula stays open", there is not False and left == "=A1*", [there, left])
        for _ in range(4):
            s.key("Escape", settle=0.5)
        s.hook("selection.set", range="D7")
        time.sleep(0.4)
        cell = s.snapshot("cell") or {}
        check(f"{name}: {what}: nothing of it in the cell", not cell.get("input"), cell)


def folder(s):
    """A folder of ada's own, made for this run."""
    name = s.unique("bin639")
    s.need(s.pg.request.post(f"{s.base}/api/folders?path=ada&name={name}").ok, "a folder")
    return f"ada/{name}"


# In the page itself, ten times a second between two paintings: asked from outside, a busy page answers late.
WATCH = """(() => { const seen = window.__seen639 = []; let last = 0;
  const look = async (at) => { requestAnimationFrame(look); const w = window.starsheets; if (at - last < 100 || !w) return; last = at;
    try { const s = JSON.parse(await w.wait(w.state())).ok, t = s.targets || {};
      seen.push([Math.round(at), t["message-bar"] && s.home ? s.home.note : null, "message:undo" in t, s.message_bar ? s.message_bar.text : null]); } catch (e) {} };
  requestAnimationFrame(look); })()"""


def on_screen(s, words, shot):
    """Drive's message with `words`: how long the page showed it (seconds), its longest standstill meanwhile, and what else was seen."""
    def looks():
        return [k for k in s.pg.evaluate("window.__seen639 || []") if words in str(k[1])]
    if not s.wait_for(looks, 40, every=0.2):
        print("never seen:", words, s.pg.url, s.wait_for(lambda: s.pg.evaluate("window.__seen639.slice(-5)"), 5), flush=True)
        return None, None, None
    s.shot(shot)
    s.wait_for(lambda: s.pg.evaluate("window.__seen639.at(-1)[1]") is None, 20)
    at = looks()
    still = max([b[0] - a[0] for a, b in zip(at, at[1:])] or [0])
    return (at[-1][0] - at[0][0]) / 1000, still / 1000, {"undo": any(k[2] for k in at), "over it": [k[3] for k in at if k[3]]}


def new_file(s, kind, where=""):
    name = s.unique(f"plan{next(count)}")
    r = s.pg.request.post(s.base + f"/api/new?kind={kind}&name={name}&folder={where}&token=m{time.time_ns()}")
    s.need(r.status == 201, "a new file", r.status)
    return r.json()["id"], name


def listed(s, fid):
    return any(f["id"] == fid for f in s.pg.request.get(s.base + "/api/files").json()["files"])


def binned(s, name):
    """Move to bin in Sheets and in Docs: Drive says so, and Undo puts the file back."""
    where = folder(s)
    for kind, path, row in (("sheet", "/", "Move to bin"), ("doc", "/docs/", "Move to bin")):
        fid, file = new_file(s, kind, where)
        s.open(path=f"{path}?file={fid}&test")
        time.sleep(3)
        s.click_text("menu:File")
        time.sleep(0.8)
        t = targets(s)
        at = t.get(row) or t.get(f"item:{row}")
        s.need(at, f"Move to bin in {kind}", sorted(t)[:60])
        s.click_xy(*at[:2], settle=3)
        s.need(s.wait_for(lambda: "file=" not in s.pg.url, 15), "Drive opens", s.pg.url)
        s.pg.wait_for_function("window.starsheets", timeout=60000)
        s.hookname = "starsheets"
        said = s.wait_for(lambda: "moved to bin" in str(note(s)["text"]), 6)
        s.shot(f"card639s-{name}-{kind}-binned")
        s.need(not listed(s, fid), "it is in the bin")
        if check(f"{name}: after a {kind}'s Move to bin Drive says so", said and file in note(s)["text"], note(s)):
            check(f"{name}: with Undo ({kind})", note(s)["undo"], note(s))
            s.click_text("message:undo")
            check(f"{name}: one click puts the {kind} back", s.wait_for(lambda: listed(s, fid), 10))
            time.sleep(1.5)
            s.shot(f"card639s-{name}-{kind}-back")
            s.pg.reload()
            s.pg.wait_for_function("window.starsheets", timeout=60000)
            time.sleep(3)
            check(f"{name}: it is said once ({kind})", "moved to bin" not in str(note(s)["text"]), note(s))


def share(s, fid, role):
    r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data=json.dumps({"people": {"bob": role}}), headers={"content-type": "application/json"})
    s.need(r.ok, "shared with bob", r.status)


def others(o, name):
    """Bob: grey rows with a file he may only see; after an editor's Move to bin there is no Undo out of ada's Bin."""
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup("two spreadsheets of ada's, for bob"):
            s.sign_in("ada", "adapassword")
            seen, _ = new_file(s, "sheet")
            mine, file = new_file(s, "sheet")
            share(s, seen, "view")
            share(s, mine, "edit")
            where = folder(s)
            ours, together = new_file(s, "sheet", where)
            r = s.pg.request.post(f"{s.base}/api/folders/sharing?path={where}", data=json.dumps({"people": {"bob": "edit"}}), headers={"content-type": "application/json"})
            s.need(r.ok, "a folder shared with bob", r.status)
    with Session(o.browser, testn=o.testn, outdir="shots") as s:
        with s.setup("bob opens the one he may see"):
            s.sign_in("bob", "bobspassword")
            s.pg.add_init_script(WATCH)
            keep_test(s)
            s.open(path=f"/?file={seen}&test")
            s.need(s.wait_for(lambda: (s.snapshot("bar") or {}).get("save") == "view", 20) or (s.snapshot("header") or {}).get("chip") == "View only",
                   "bob may only look", [s.snapshot("bar"), s.snapshot("header")])
        rows(s, f"{name}-viewer")
        for row in ("Share", "Rename", "Move to bin"):
            there = pick(s, "File", row, settle=1.5)
            check(f"{name}: a viewer's {row} does nothing", there and f"file={seen}" in s.pg.url and not s.snapshot("share") and not s.snapshot("message"),
                  [there, s.pg.url])
            s.pg.keyboard.type("zz")
            for _ in range(3):
                s.key("Escape", settle=0.4)
        check(f"{name}: and its name stays", "zz" not in str(s.snapshot("file")), s.snapshot("file"))
        for method, url in (("post", f"/api/files/{seen}/rename?name=Mine.xlsx"), ("delete", f"/api/files/{seen}")):
            check(f"{name}: the server refuses a viewer's {method}", getattr(s.pg.request, method)(s.base + url).status == 403)
        for fid in (mine, ours):
            s.open(path=f"/?file={fid}&test")
            time.sleep(3)
            s.need(pick(s, "File", "Move to bin", settle=0), "the row is pressed")  # the page leaves for Drive now: ask it nothing
            what, called = ("shared by itself", file) if fid == mine else ("in a shared folder", together)
            stays, still, seen = on_screen(s, f"{called}.xlsx\u201d moved to bin", f"card639s-{name}-owners-bin-{'own' if fid == mine else 'folder'}")
            check(f"{name}: {what}: Drive says it went to the bin, and offers no Undo", seen and not seen["undo"] and not seen["over it"], seen)
            check(f"{name}: {what}: it stays long enough to read (4 s)", stays and stays >= 3.5, f"{stays} s, of which the page stood still for {still} s at a time")
            check(f"{name}: {what}: what ada shared is said after it", s.wait_for(lambda: "with you" in str(s.snapshot("message_bar")), 5), s.snapshot("message_bar"))
            s.need(s.pg.request.get(f"{s.base}/api/files/{fid}").status != 200, "it is in ada's bin")


def slides(s, name):
    """Slides' comment key."""
    s.open("slides")
    time.sleep(2)
    s.hook("shape.insert", preset="rect", rect=[40, 40, 300, 150])
    listen(s)
    s.key("ctrl+alt+m")
    check(f"{name}: Ctrl+Alt+M opens the comment window", s.wait_for(lambda: (s.snapshot("shell.comment") or {}).get("open", s.snapshot("shell.comment")), 6),
          s.snapshot("shell.comment"))
    said = heard(s)
    check(f"{name}: that key is not also the browser's", said and all(p for _, p in said), said)
    s.shot(f"card639s-{name}-slides-comment")
    s.key("Escape")
    s.click_text("menu:Insert")
    time.sleep(0.8)
    s.shot(f"card639s-{name}-slides-insert")
    s.key("Escape")
    s.key(BARS)
    s.key("alt+slash")
    s.pg.keyboard.type("rename", delay=40)
    time.sleep(0.6)
    s.key("Return", settle=1.2)
    s.shot(f"card639s-{name}-slides-rename")
    check(f"{name}: Slides' Rename shows the hidden menus and the name's box", s.snapshot("shell.renaming") and "menu:File" in targets(s))


def pictures(s, name):
    for width in (1200, 1440):
        s.pg.set_viewport_size({"width": width, "height": 800})
        time.sleep(1.5)
        for menu, want in MENUS.items():
            open_menu(s, menu)
            s.shot(f"card639p-{name}-{width}-{menu}")
            for sub in [r for r in want if r.startswith("submenu:")]:
                s.click_xy(*targets(s)[sub][:2], settle=0.7)
                s.shot(f"card639p-{name}-{width}-{menu}-{sub[8:].replace(' ', '')}")
            for _ in range(3):
                s.key("Escape", settle=0.3)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--pictures", action="store_true")
    ap.add_argument("--bob", action="store_true", help="only somebody else's files")
    o = ap.parse_args()
    for theme in () if o.bob else ("light", "dark"):
        with Session(o.browser, testn=o.testn, outdir="shots", theme=theme) as s:
            with s.setup("sign in"):
                s.sign_in("ada", "adapassword")
                keep_test(s)
            parts = [pictures] if o.pictures else [rows, things, keys, after_history, half_formula, binned, slides] if theme == "light" else [rows]
            for part in parts:
                name = f"{theme}"
                try:
                    if part not in (binned, slides):
                        s.open("sheets")
                        time.sleep(2)
                        if compact(s):  # the account keeps it: a run that was cut off leaves the menus hidden
                            s.key(BARS)
                    part(s, name)
                except Exception as e:  # one part must not hide the others
                    s.shot(f"card639s-{name}-{part.__name__}-FAILED")
                    check(f"{name}: {part.__name__} finished", False, repr(e))
    if not o.pictures:
        others(o, "bob")
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
