#!/usr/bin/env python3
"""Card 645: the Find bar of Slides with real keys and clicks. ada's new presentation: slide 1 "cat and dog", slide 2
"a cat" with "The cat sleeps" in its notes, slide 3 "category".
 1. Ctrl+F, "cat": 1 of 4 on slide 1, the words marked under the bar. Enter, Enter: "in the notes". Shift+F3: back.
 2. Escape and Delete / Enter / a letter right after each other: the slide with the match keeps its box and there is no new slide.
 3. F3 on the page opens the bar with the last words; the browser's own find box stays shut.
 4. Ctrl+H, cat, Tab, cow, Replace: only the shown one. Ctrl+Z in the bar brings it back.
 5. Replace all, "4 replaced.", then one Ctrl+Z on the page.
 6. Zoomed in, the match is inside the page.
 7. A real click on the slide, then Delete with nothing selected; then a click on the box and Delete does delete it.
 8. A slideshow closes the bar.
Then with bob, who may only view: he finds, has no Replace, and the command says no; the capitals are grey for him.
11. Format > Text > Capitalisation, in place of the old Shift+F3: grey with only the cursor in a word; with two words
    selected it changes those and one Ctrl+Z brings them back; the menu search finds it. The same rows as in Docs.
Pictures: 1280 and 700 wide, light and dark, with Replace, beside the bar of Sheets: as high, the same parts in the same order.
Run: starbase-browser-kit run JOB testing/card645-slides-find-bar-input.py [firefox]"""
import copy
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
TEXTS = ["cat and dog", "a cat", "category"]


def fill(s):
    s.open("slides")
    s.need(s.wait_for(lambda: s.snapshot("slides"), secs=30), "a presentation is open")
    for i, text in enumerate(TEXTS):
        if i:
            s.hook("slide.new")
        s.hook("shape.insert", preset="rect", rect=[80, 160, 400, 90], text=text)
        if i == 1:
            s.hook("slide.notes", text="The cat sleeps")
    s.hook("slide.go", index=0)
    time.sleep(1)


def bar(s):
    return s.snapshot("shell.find") or {}


def texts(s):
    """The words on each slide, going there and back."""
    was, out = s.snapshot("current"), []
    for i in range(s.snapshot("slides") or 0):
        s.hook("slide.go", index=i)
        time.sleep(0.4)
        dump = s.snapshot("shapeDump") or ""
        out.append(" ".join(re.findall(r'text: "([^"]+)"', dump)))
    s.hook("slide.go", index=was)
    time.sleep(0.4)
    return out


def run(browser, base):
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} | read: {detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        find = lambda k: bar(s).get(k)
        targets = lambda: s.snapshot("targets") or {}
        shown = lambda: next((m["rect"] for m in find("onSlide") or [] if m["shown"]), None)

        def counts(name, want, slide):
            got = lambda: (find("count"), s.snapshot("current"))
            ok(name, s.wait_for(lambda: got() == (want, slide), secs=4), got())

        def press(name):
            if name in targets():
                s.click_text(name)
                time.sleep(0.6)
                return True
            return False

        def type_in(text):
            s.key("ctrl+a", settle=0.2)
            s.pg.keyboard.type(text, delay=60)
            time.sleep(0.6)

        with s.setup():
            s.sign_in("ada")
            fill(s)
            start = texts(s)
            s.need([t.strip() for t in start] == TEXTS, "the slides are filled", start)
        s.pg.mouse.move(640, 420)
        s.pg.mouse.wheel(0, 200)
        time.sleep(0.5)
        s.pg.mouse.wheel(0, -400)
        time.sleep(0.5)
        s.hook("slide.go", index=0)

        s.key("ctrl+f", settle=0.8)
        type_in("cat")
        counts("1. typing shows the first match", "1 of 4", 0)
        mark = shown()
        close = targets().get("find:close")
        ok("1. it is marked, under the bar", bool(mark and close) and mark[1] > close[1], (mark, close))
        s.pg.keyboard.press("Enter")
        counts("1. Enter goes to the next", "2 of 4", 1)
        s.pg.keyboard.press("Enter")
        counts("1. and to the notes", "3 of 4, in the notes", 1)
        s.shot(f"{browser}-notes")
        s.key("shift+F3", settle=0.8)
        counts("1. Shift+F3 goes back", "2 of 4", 1)

        for key in ("Delete", "Enter", "x"):
            s.key("ctrl+f", settle=0.6)
            type_in("cat")
            s.pg.keyboard.press("Enter")
            time.sleep(0.4)
            s.pg.keyboard.press("Escape")
            s.pg.keyboard.press(key)
            time.sleep(0.8)
            ok(f"2. Escape and {key}: nothing changed", texts(s) == start and not find("open"), texts(s))
            s.hook("slide.go", index=0)

        s.key("F3", settle=0.8)
        ok("3. F3 opens the bar with the last words", find("open") and find("find") == "cat", bar(s))
        s.pg.keyboard.press("Escape")
        time.sleep(0.5)
        s.hook("slide.go", index=0)

        s.key("ctrl+h", settle=0.8)
        type_in("cat")
        s.pg.keyboard.press("Tab")
        time.sleep(0.2)
        type_in("cow")
        at = s.snapshot("current")
        press("find:replace")
        want = [t.replace("cat", "cow", 1) if i == at else t for i, t in enumerate(start)]
        ok("4. Replace changes the shown match only", texts(s) == want, (at, texts(s)))
        press("find:with")
        s.key("ctrl+z", settle=0.8)
        ok("4. Ctrl+Z there is the page's Undo", texts(s) == start, texts(s))

        press("find:all")
        ok("5. Replace all says how many", find("said") == "4 replaced.", find("said"))
        ok("5. and did", texts(s) == [t.replace("cat", "cow") for t in start], texts(s))
        s.shot(f"{browser}-replaced")
        s.pg.keyboard.press("Escape")
        time.sleep(0.5)
        s.key("ctrl+z", settle=1.0)
        ok("5. one Undo on the page brings all back", texts(s) == start, texts(s))

        s.hook("slide.go", index=0)
        s.hook("view.zoom", percent=300)
        s.key("ctrl+f", settle=0.8)
        type_in("dog")
        r = shown()
        inside = lambda r: bool(r) and 0 < r[0] and r[2] < 1280 and targets()["find:close"][1] < r[1] and r[3] < 800
        ok("6. zoomed in, the match is on the page", inside(r), r)
        s.shot(f"{browser}-zoomed")
        s.pg.keyboard.press("Escape")
        s.hook("view.fit")
        time.sleep(0.8)

        s.key("ctrl+f", settle=0.6)
        type_in("dog")
        r = shown() or [600, 300, 640, 320]
        mid = ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
        s.pg.keyboard.press("Escape")
        time.sleep(0.4)
        s.click_xy(mid[0], mid[1] + 200)
        s.pg.keyboard.press("Delete")
        time.sleep(0.6)
        ok("7. Delete after a click beside it changes nothing", texts(s) == start, texts(s))
        s.click_xy(*mid)
        s.pg.keyboard.press("Escape")
        time.sleep(0.3)
        s.pg.keyboard.press("Delete")
        time.sleep(0.6)
        ok("7. control: a box picked by hand is deleted", texts(s) != start, texts(s))
        s.key("ctrl+z", settle=0.8)

        s.key("ctrl+f", settle=0.6)
        type_in("cat")
        s.hook("show.fromStart")
        time.sleep(1.0)
        ok("8. a slideshow closes the bar", s.snapshot("showing") and find("open") is False, bar(s))
        s.pg.keyboard.press("Escape")
        time.sleep(1.0)
        print(f"SBK browser: {browser}", flush=True)
        viewer(s, ok)
    capitals(browser, base, ok)
    for theme in ("light", "dark"):
        pictures(browser, base, theme, ok)
    return wrong


def viewer(s, ok):
    with s.setup():
        s.need(s.wait_for(lambda: s.snapshot("shell.saved") == "saved", secs=30), "saved", s.snapshot("shell.saved"))
        fid = re.search(r"file=([^&]+)", s.pg.url).group(1)
        r = s.pg.request.post(f"{s.base}/api/files/{fid}/sharing", data={"people": {"bob": "view"}})
        s.need(r.ok, "shared with bob", r.status)
        ctxb = s.b.new_context(viewport={"width": 1280, "height": 800})
        r = ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"})
        s.need(r.ok, "bob signs in", r.status)
        bob = copy.copy(s)
        bob.ctx, bob.pg, bob.user = ctxb, ctxb.new_page(), "bob"
        bob.open("slides", path=f"/slides/?file={fid}&test")
        s.need(bob.wait_for(lambda: bob.snapshot("slides") == 3, secs=40), "bob has the file open")
        bob.pg.bring_to_front()
    bob.pg.keyboard.press("Control+h")
    time.sleep(0.8)
    bob.pg.keyboard.type("cat", delay=60)
    time.sleep(0.8)
    names = [n for n in (bob.snapshot("targets") or {}) if n.startswith("find:")]
    ok("9. a viewer finds", bar(bob).get("count") == "1 of 4", bar(bob))
    ok("9. and has no Replace", "find:box" in names and not {"find:all", "find:replace", "find:with"} & set(names), names)
    try:
        said = bob.hook("text.replace", text="cat", **{"with": "cow"})
    except Exception as e:  # the hook raises what the command refuses
        said = e
    time.sleep(0.6)
    ok("9. the command refuses too", "only view" in str(said) and "cow" not in " ".join(texts(bob)), said)
    bob.pg.keyboard.press("Escape")
    time.sleep(0.4)
    bob.hook("slide.go", index=0)
    bob.hook("edit.selectAll")
    time.sleep(0.4)
    was, at = texts(bob), open_capitals(bob)
    bob.pg.mouse.move(*at[1])
    time.sleep(1.2)
    bob.shot("viewer-capitals")
    bob.click_xy(*at[1], settle=0.6)
    shut(bob)
    ok("9. the capitals are grey for a viewer", texts(bob) == was, texts(bob))


CAPITALS = ["lowercase", "UPPERCASE", "Title Case"]


def open_capitals(s):
    """Format > Text > Capitalisation, opened with the mouse; the middles of its rows."""
    middle = lambda name: next((r for n, r in (s.snapshot("targets") or {}).items() if n in (name, f"item:{name}")), None)
    s.click_text("menu:Format")
    for name in ("Text", "Capitalisation"):
        s.need(s.wait_for(lambda: middle(name), secs=6), f"the menu has {name}", sorted(s.snapshot("targets") or {}))
        time.sleep(0.4)
        s.click_xy(*middle(name)[:2], settle=0.8)
    s.wait_for(lambda: middle(CAPITALS[-1]), secs=6)
    return [(middle(n) or [None, None])[:2] for n in CAPITALS]


def shut(s):
    for _ in range(3):
        s.pg.keyboard.press("Escape")
        time.sleep(0.3)


def capitals(browser, base, ok):
    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="light") as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        with s.setup():
            s.sign_in("ada")
            fill(s)
        first = lambda: texts(s)[0].strip()

        def words(keys):
            """Into the box of slide 1 with the keyboard: the cursor at the start, then `keys`."""
            s.hook("slide.go", index=0)
            s.hook("edit.selectAll")
            s.hook("text.edit")
            time.sleep(0.4)
            for k in ("Control+Home", *keys):
                s.pg.keyboard.press(k)
                time.sleep(0.15)
            time.sleep(0.4)

        two = ["Control+ArrowRight", "Control+Shift+ArrowRight", "Control+Shift+ArrowRight"]
        for name, want in zip(CAPITALS[1:], ("cat AND DOG", "cat And Dog")):
            words(two)
            at = open_capitals(s)
            if name == CAPITALS[1]:
                s.shot(f"{browser}-capitals-slides")
            s.click_xy(*at[CAPITALS.index(name)], settle=0.8)
            ok(f"11. {name} changes the selected words", first() == want, first())
            words([])
            s.key("ctrl+z", settle=0.8)
            ok(f"11. {name}: one Ctrl+Z brings them back", first() == TEXTS[0], first())

        words(["ArrowRight"])
        at = open_capitals(s)
        s.pg.mouse.move(*at[1])
        time.sleep(1.2)
        s.shot(f"{browser}-capitals-grey")
        s.click_xy(*at[1], settle=0.6)
        shut(s)
        ok("11. only the cursor in a word: grey, nothing changed", first() == TEXTS[0], first())

        words(two)
        s.key("alt+slash", settle=1.0)
        s.pg.keyboard.type("uppercase", delay=60)
        time.sleep(0.8)
        s.shot(f"{browser}-capitals-search")
        s.pg.keyboard.press("Enter")
        time.sleep(0.8)
        ok("11. the menu search finds it", first() == "cat AND DOG", first())

        s.open("docs")
        s.need(s.wait_for(lambda: "menu:Format" in (s.snapshot("targets") or {}), secs=40), "a document is open")
        there = open_capitals(s)
        s.shot(f"{browser}-capitals-docs")
        same = lambda rows: [(round(x - rows[0][0]), round(y - rows[0][1])) for x, y in rows]
        ok("11. the rows stand as in Docs", all(x for x, _ in there + at) and same(there) == same(at), (at, there))


def parts(s):
    """The bar's parts from left to right in each row, their middles beside the first one's."""
    all_ = {n: r for n, r in (s.snapshot("targets") or {}).items() if n.startswith("find:")}
    x, y = all_["find:box"][:2]
    order = sorted(all_, key=lambda n: (round((all_[n][1] - y) / 10), all_[n][0]))
    return [(n, round(all_[n][0] - x), round(all_[n][1] - y)) for n in order]


def pictures(browser, base, theme, ok):
    got = {}
    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.sign_in("ada")
        fill(s)
        s.key("ctrl+h", settle=0.8)
        s.pg.keyboard.type("cat", delay=60)
        s.pg.keyboard.press("Enter")
        for name in ("slide", "notes"):
            for width in (1280, 700):
                s.pg.set_viewport_size({"width": width, "height": 800})
                time.sleep(1.0)
                s.shot(f"{browser}-slides-{name}-{width}-{theme}")
                got[name, width] = parts(s)
            s.pg.keyboard.press("Enter")
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.open("sheets")
        s.need(s.wait_for(lambda: s.snapshot("active"), secs=30), "a sheet is open")
        s.hook("cell.set", cell="A1", input="cat")
        s.hook("cell.set", cell="A2", input="a cat")
        s.key("ctrl+h", settle=0.8)
        s.pg.keyboard.type("cat", delay=60)
        for width in (1280, 700):
            s.pg.set_viewport_size({"width": width, "height": 800})
            time.sleep(1.0)
            s.shot(f"{browser}-sheets-{width}-{theme}")
            at = {n: x for n, x, _ in got["slide", width]}
            ok(f"10. the buttons are round, {width} wide, {theme}", at["find:next"] - at["find:prev"] == 40, at)
            ok(f"10. as in Sheets, {width} wide, {theme}", len(got["slide", width]) == 9 and got["slide", width] == parts(s), (got["slide", width], parts(s)))


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
