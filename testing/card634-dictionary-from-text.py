#!/usr/bin/env python3
"""Card 634, delivery 3: the person's dictionary reached from the text itself.

In SBK_BROWSER (chromium or firefox), each case with a new person of its own, real mouse and keys:
 docs     the page: right-click on a word of the language, on one of their own ("...s" at its end), on a marked word; Remove and
          Add at once, with Undo; Ctrl+Z is the document's; the window opens from the menu and the message and gives the
          keyboard back; the Spelling panel's Add says the same.
 slides   the same in a text box, and with the Find bar open beside it (card 645).
 kanban   the same in a card's title and its notes; the card stays open, with the text as it was typed.
 sheets   a marked word in a cell being edited: Add, Undo, the window; the half typed cell stays open and as it was.
 lost     Docs: the server adds the word but its answer never comes. Undo before that is known still takes it out on the
          server; afterwards the message says what is the matter, and Remove in the menu takes it out.
 typing   each app: after Undo, after closing the message and after My dictionary, what is typed at once goes on in the
          text, at the caret.
 refused  each app: the server refuses the word; the message says it was not added and why, and it stays marked.
 cross    a word added in Docs is known in Slides and in a card; taken out in the card, Docs marks it again.
 view     Docs, somebody who may only look: their own dictionary still works, the document is the same.
 pictures the menu and the message in each app, light and dark, 1200 and 1440.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, set_theme

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "docs,slides,kanban,sheets,typing,refused,cross,lost,view,pictures,pictures-dark").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
res = []
PRE = {"docs": "context: word:", "slides": "word:", "kanban": "kanban:spell:", "sheets": "spell:word:"}
OWN = {"docs": "spell.myWords", "slides": "spelling.myWords", "sheets": "spell.words", "kanban": "home.kanban.spell.words"}


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="dark" if case.endswith("dark") else "light") as s:
        pg, rq = s.pg, s.ctx.request
        letters = lambda: "".join(chr(97 + b % 26) for b in secrets.token_bytes(6))
        own, new = "Qq" + letters(), "qz" + letters()
        # Slides knows a word of theirs only as it is kept, not with an "s" at its end.
        line = f"House {own}{'s' if case in ('docs', 'kanban') else ''} {new} two"

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:500], flush=True)

        def js(r):
            assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
            return r.json()

        with s.setup():
            oc = s.b.new_context()
            js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            js(oc.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
            s.sign_in(u, p)
        words = lambda: sorted(js(rq.get(s.base + "/api/words"))["words"])
        put = lambda word: js(rq.post(s.base + "/api/words", data=json.dumps({"word": word}), headers=H))
        tg = lambda: s.snapshot("targets") or {}
        on_account = lambda *w: s.wait_for(lambda: words() == sorted(x.lower() for x in w), 15)

        def bar():
            b = s.snapshot("message_bar") or s.snapshot("bar") or {}
            return b if isinstance(b, str) else b.get("text")

        def says(t):
            return s.wait_for(lambda: bar() == t, 10)

        def press(name):
            """A row of the menu, or a button of the message."""
            s.click_text(name, settle=1)

        def window_open():
            return "dict:add" in tg() or "dict:find" in tg()

        def close_window():
            for _ in range(3):
                if not s.wait_for(window_open, 1):
                    return True
                s.key("Escape")
                time.sleep(0.5)
            return not window_open()

        class App:
            def __init__(self, app, where="title"):
                self.app, self.pre, self.where = app, PRE[app], where

            def open(self, content=None):
                app, content = self.app, content or line
                if app == "docs":
                    s.open("docs")
                    assert s.wait_for(lambda: s.snapshot("spell.dictionary") == "ready" and s.snapshot("spell.load") == "ok", 60), s.snapshot("spell")
                    s.hook("text.insert", text=content)
                    s.hook("caret.docEnd")
                    time.sleep(1)
                    c = s.snapshot("caret")
                    self.y, self.x1, self.x0 = c["y"] + c["h"] / 2, c["x"], c["x"] - 9 * len(content)
                    s.click_xy(c["x"] + 60, self.y)
                elif app == "slides":
                    s.open("slides")
                    assert s.wait_for(lambda: s.snapshot("spelling.dictionary") and s.snapshot("spelling.kept") == "Server", 60), s.snapshot("spelling")
                    time.sleep(3)
                    s.click_text("menu:Insert")
                    time.sleep(0.5)
                    s.click_text("item:Text box")
                    pg.mouse.move(420, 260)
                    pg.mouse.down()
                    pg.mouse.move(700, 330, steps=5)
                    pg.mouse.move(1000, 400, steps=5)
                    pg.mouse.up()
                    time.sleep(1)
                    pg.keyboard.type(content, delay=50)
                    time.sleep(2)
                    self.y, self.x0, self.x1 = None, 424, 760
                    s.shot(f"{BR}-{case}-slides-open")
                elif app == "kanban":
                    board = {"version": 1, "columns": [{"name": "To do", "cards": [{"title": "x", "number": None, "description": "", "label": "", "due": "", "checklist": []}]}]}
                    r = js(rq.post(s.base + f"/api/files?name=dict-{secrets.token_hex(3)}.kanban&folder=&as_is=1", data=json.dumps(board)))
                    pg.goto(s.base + f"/?board={r['id']}&test", wait_until="commit")
                    pg.wait_for_function("window.starsheets", timeout=180000)
                    s.hookname = "starsheets"  # opened by address: the page before may have been Slides
                    s.need_text("kanban:card:0:0")
                    s.click_text("kanban:expand:0:0")
                    s.need_text("kanban:card-title")
                    assert s.wait_for(lambda: s.snapshot("home.kanban.spell.loaded"), 40)
                    self.field(content)
                else:
                    s.open("sheets")
                    s.click_xy(400, 330)
                    s.key("F2")
                    pg.keyboard.type(content, delay=50)
                    assert s.wait_for(lambda: s.snapshot("spell.marked"), 40), s.snapshot("spell")

            def field(self, content):
                """Types `content` in the field this case is about."""
                name = "kanban:card-title" if self.where == "title" else "kanban:card-description"
                s.click_text(name)
                s.key("ctrl+a")
                pg.keyboard.type(content, delay=50)
                time.sleep(1.5)
                m = s.wait_for(lambda: [v for k, v in tg().items() if k.startswith(f"kanban:spell:{self.where}:")], 10)
                x, y = m[-1][:2]  # the marked word; the others are before it on the same line
                self.y, self.x0, self.x1 = y, x - 230, x + 30

            def text(self):
                if self.app == "docs":
                    return (s.snapshot("text") or "").strip()
                if self.app == "sheets":
                    return s.snapshot("typing.text") or s.snapshot("cell.input") or ""
                if self.app == "kanban":
                    card = s.snapshot("home.kanban.cardEdit") or {}
                    return card.get("title" if self.where == "title" else "description")
                return "".join(re.findall(r'text: "((?:[^"\\]|\\.)*)"', s.snapshot("shapeDump") or ""))

            def menu(self, want, never=()):
                """Right-clicks (Sheets: clicks a marked word) along the line until the menu has the row `want`."""
                if self.app == "sheets":
                    x, y = s.snapshot("activeXY")
                    s.click_xy(x - 18, y)
                    return s.wait_for(lambda: self.pre + want in tg(), 5)
                ys = [self.y] if self.y else [262, 272, 282, 292]
                for y in ys:
                    x = self.x0
                    while x < self.x1 + 8:
                        s.click_xy(x, y, button=3, settle=0.7)
                        t = tg()
                        if self.pre + want in t and not any(self.pre + n in t for n in never):
                            self.y = y
                            return True
                        # On a card without the menu, Escape would close the card.
                        if self.app != "kanban" or self.pre + "dictionary" in t:
                            s.key("Escape")
                        time.sleep(0.25)
                        x += 16
                s.shot(f"{BR}-{case}-{self.app}-no-{want}")
                return False

        def rows(a):
            t = tg()
            return [n for n in ("add", "remove", "dictionary") if a.pre + n in t]

        def main_case(a):
            """What is the same in Docs, Slides and Kanban."""
            start = a.text()
            s.need(a.menu("dictionary", never=("remove", "add")), "a right-click on a word of the language", list(tg())[-20:])
            rec("a word of the language has only My dictionary", rows(a) == ["dictionary"], rows(a))
            s.key("Escape")
            s.need(a.menu("remove"), "a right-click on one of their own words", list(tg())[-20:])
            rec("one of their own words: Remove, then My dictionary", rows(a) == ["remove", "dictionary"], rows(a))
            press(a.pre + "remove")
            rec("the message names the word as it is kept", says(f"Removed \u201c{own}\u201d"), bar())
            rec("it is gone from the account at once", on_account(), words())
            press("message-bar:action")
            rec("Undo puts it back on the account", on_account(own), words())
            s.need(a.menu("add"), "a right-click on a marked word", list(tg())[-20:])
            rec("a marked word: Add, then My dictionary", rows(a) == ["add", "dictionary"] or a.app == "docs", rows(a))
            press(a.pre + "add")
            rec("the message says it is added", says(f"\u201c{new}\u201d added"), bar())
            rec("the account has it", on_account(own, new), words())
            press("message-bar:action")
            rec("Undo takes it out again", on_account(own), words())
            s.need(a.menu("add"), "it is marked again")
            press(a.pre + "add")
            s.need(says(f"\u201c{new}\u201d added"), "added once more", bar())
            press("message-bar:second")
            rec("My dictionary opens from the message", s.wait_for(window_open, 10))
            pg.keyboard.type(new[:4], delay=40)
            time.sleep(0.6)
            s.shot(f"{BR}-{case}-window")
            rec("Escape closes it", close_window())
            rec("the text is as it was", a.text() == start, (start, a.text()))
            s.need(a.menu("dictionary", never=("remove", "add")), "the menu once more")
            press(a.pre + "dictionary")
            rec("My dictionary opens from the menu", s.wait_for(window_open, 10))
            close_window()

        def beside_find(a):
            """The same with the Find bar open (card 645). A click on the message leaves the keyboard in the bar."""
            find = lambda k: s.snapshot(f"shell.find.{k}")
            start, slides = a.text(), s.snapshot("slides")

            def search():
                s.key("ctrl+f", settle=0.6)
                s.key("ctrl+a", settle=0.2)
                pg.keyboard.type("Hous", delay=60)
                s.need(s.wait_for(lambda: find("find") == "Hous" and find("onSlide"), 10), "found", s.snapshot("shell.find"))

            search()
            x0, y0, x1, y1 = find("onSlide")[0]["rect"]
            a.y, a.x0, a.x1 = (y0 + y1) / 2, x1 + 20, x1 + 340
            s.need(a.menu("remove"), "the menu beside the bar", list(tg())[-20:])
            s.key("Escape")
            rec("Escape closes the menu and not the bar", find("open") and not rows(a), rows(a))
            s.need(a.menu("remove"), "the menu again")
            press(a.pre + "remove")
            search()
            press("message-bar:action")
            pg.keyboard.type("e", delay=60)
            rec("after Undo in the message typing goes on in the bar", s.wait_for(lambda: find("find") == "House", 5), s.snapshot("shell.find"))
            s.need(a.menu("remove"), "it is back")
            press(a.pre + "remove")
            s.need(a.menu("add"), "it is marked")
            press(a.pre + "add")
            search()
            press("message-bar:second")
            s.need(s.wait_for(window_open, 10), "My dictionary opens")
            pg.keyboard.type("qz", delay=40)
            rec("its letters are not the bar's", find("find") == "Hous", find("find"))
            rec("Escape closes the window and not the bar", close_window() and find("open"), s.snapshot("shell.find"))
            pg.keyboard.type("e", delay=60)
            rec("after My dictionary too", s.wait_for(lambda: find("find") == "House", 5), s.snapshot("shell.find"))
            s.shot(f"{BR}-slides-beside-find")
            pg.keyboard.press("Enter")
            time.sleep(0.6)
            rec("Enter is the bar's: no new slide", s.snapshot("slides") == slides, s.snapshot("slides"))
            s.key("Escape")
            rec("Escape closes the bar", s.wait_for(lambda: find("open") is False, 5))
            rec("the text is as it was", a.text() == start, (start, a.text()))

        if case == "docs":
            with s.setup():
                put(own)
                a = App("docs")
                PRE["docs"] = a.pre
                a.open()
                add = "context: Add to Dictionary"
            real_menu, real_press = a.menu, press

            def menu(want, never=()):
                if want != "add":
                    return real_menu(want, never)
                a.pre, keep = "context: ", a.pre
                try:
                    return real_menu("Add to Dictionary")
                finally:
                    a.pre = keep
            a.menu = menu
            press = lambda n: real_press(add if n == a.pre + "add" else n)
            main_case(a)
            pg.keyboard.type("!", delay=40)
            rec("typing goes on in the document", s.wait_for(lambda: "!" in a.text(), 10), a.text())
            before = words()
            s.key("ctrl+z")
            rec("Ctrl+Z takes back the typing, not the dictionary", s.wait_for(lambda: "!" not in a.text(), 10) and words() == before, (a.text(), words()))
            js(rq.post(s.base + "/api/words/remove", data=json.dumps({"word": new}), headers=H))
            s.open("docs")
            a.open(f"The {new} cat. ")
            s.hook("caret.docStart")
            s.key("F7")
            s.need(s.wait_for(lambda: (s.snapshot("shell.spelling.view") or {}).get("words") == new, 20), "the panel shows it", s.snapshot("shell.spelling"))
            s.click_text("spelling:add")
            rec("the Spelling panel's Add says it too", says(f"\u201c{new}\u201d added"), bar())
            s.shot(f"{BR}-docs-panel-message")
            press("message-bar:action")
            rec("with an Undo for the dictionary only", on_account(own) and new in a.text(), (words(), a.text()))
            return

        if case in ("slides", "kanban"):
            with s.setup():
                put(own)
                a = App(case)
                a.open()
            main_case(a)
            if case == "slides":
                beside_find(a)
            if case == "kanban":
                rec("the card is still open", "kanban:card-title" in tg())
                js(rq.post(s.base + "/api/words/remove", data=json.dumps({"word": new}), headers=H))
                with s.setup():
                    a = App("kanban", "description")
                    a.open()
                main_case(a)
                rec("the card is still open, from its notes too", "kanban:card-title" in tg())
            return

        if case == "sheets":
            with s.setup():
                a = App("sheets")
                a.open(new)
            s.need(a.menu("add"), "the suggestions of a marked word", s.snapshot("spell"))
            rec("Add, then My dictionary", rows(a) == ["add", "dictionary"], rows(a))
            press("spell:word:add")
            rec("the message says it is added", says(f"\u201c{new}\u201d added"), bar())
            rec("the account has it", on_account(new), words())
            press("message-bar:action")
            rec("Undo takes it out, the mark is back", on_account() and s.wait_for(lambda: s.snapshot("spell.marked") == [new], 10), (words(), s.snapshot("spell")))
            s.need(a.menu("dictionary"), "the suggestions again")
            press("spell:word:dictionary")
            rec("My dictionary opens", s.wait_for(window_open, 10))
            pg.keyboard.type("zz", delay=40)
            close_window()
            # In the word at the caret, where the click on it was: the window gives the keyboard back with the caret.
            pg.keyboard.type(" more", delay=50)
            time.sleep(0.5)
            s.shot(f"{BR}-sheets-after-window")
            s.key("Return")
            time.sleep(0.5)
            s.click_xy(400, 330)
            got = s.snapshot("cell.input")
            rec("the half typed cell was still open: nothing lost, nothing of the window in it", " more" in (got or "") and got.replace(" more", "") == new, got)
            return

        if case.startswith("typing"):  # typing-slides: that app alone
            for app in case.split("-")[1:] or ("docs", "slides", "kanban", "sheets"):
                with s.setup():
                    if own.lower() not in words():
                        put(own)
                    a = App(app)
                    a.open(new if app == "sheets" else line)
                if app == "slides":
                    # On the word at once, with the caret still in the text: Escape would leave only the box picked,
                    # and typing then replaces all its words, as it should.
                    a.y, a.x0 = 275, 505
                start = a.text()
                s.need(new in start, f"{app}: the text can be read", start)
                pick = "add" if app == "sheets" else "remove"

                def goes_on(after, ch):
                    """Typed straight after the click before it: both letters stand together in the text."""
                    pg.keyboard.type(ch)
                    ok = s.wait_for(lambda: ch in a.text() and a.text().replace(ch, "") == start, 2)
                    rec(f"{app}: typing goes on after {after}", ok, (start, a.text()))
                    if not ok:
                        s.shot(f"{BR}-{app}-lost-{after.split()[-1]}")
                        print("   ", {k: s.snapshot(k) for k in ("home.kanban.cardDialog", "home.kanban.open", "typing", "message_bar", "bar")}, flush=True)
                    if ok:
                        for _ in ch:
                            s.key("BackSpace", settle=0.2)
                    s.need(s.wait_for(lambda: a.text() == start, 5), "the text is as before", a.text())

                s.need(a.menu(pick), f"{app}: the menu", list(tg())[-20:])
                s.click_text(a.pre + pick, settle=0)
                goes_on("a row of the menu", "12")
                s.need(bar(), "the message is still there")
                s.click_text("message-bar:action", settle=0)
                s.shot(f"{BR}-{app}-after-undo")
                goes_on("Undo", "34")
                s.need(a.menu(pick), f"{app}: the menu again", list(tg())[-20:])
                press(a.pre + pick)
                if app == "sheets":
                    s.need(bar(), "the message is still there")
                    s.click_text("message-bar:second", settle=1)
                    s.need(window_open(), "the window")
                    s.need(close_window(), "closed")
                    goes_on("My dictionary", "56")
                else:
                    s.need(bar(), "the message is still there")
                    s.click_text("message-bar:close", settle=0)
                    goes_on("closing the message", "56")
            return

        if case == "lost":
            with s.setup():
                a = App("docs")
                a.open()
                held = []

                def hold(x):
                    if x.request.method != "GET" and not held:
                        x.fetch()  # the server does it
                        held.append(x)  # and the page doesn't hear of it yet
                    else:
                        x.continue_()
                pg.route(re.compile("/api/words"), hold)
                a.pre = "context: "
                assert a.menu("Add to Dictionary"), list(tg())[-20:]
            press("context: Add to Dictionary")
            s.need(s.wait_for(lambda: held and len(words()) == 1, 15), "the server has the word, the page doesn't know", words())
            s.need(says_any(bar, "added"), "the message", bar())
            press("message-bar:action")
            held[0].abort()
            rec("Undo before the answer is lost takes it out on the server as well", s.wait_for(lambda: words() == [], 40), words())
            time.sleep(4)
            rec("and it stays out", words() == [], words())
            held.clear()
            s.need(a.menu("Add to Dictionary"), "it is marked again", list(tg())[-20:])
            press("context: Add to Dictionary")
            s.need(s.wait_for(lambda: held and len(words()) == 1, 15), "the server has it once more", words())
            held[0].abort()
            rec("the message says that the answer was lost", says_any(bar, "kept in this browser"), bar())
            s.shot(f"{BR}-docs-lost")
            time.sleep(12)  # it asks again by itself
            rec("the word is there once", len(words()) == 1, words())
            a.pre = PRE["docs"]
            s.need(a.menu("remove"), "it is one of their own words", list(tg())[-20:])
            press(a.pre + "remove")
            rec("Remove takes it out", on_account(), words())
            return

        if case == "refused":
            pg.route(re.compile("/api/words"), lambda x: x.continue_() if x.request.method == "GET" else x.fulfill(
                status=400, content_type="application/json", body=json.dumps({"error": "Your dictionary is full."})))
            for app in ("docs", "slides", "kanban", "sheets"):
                with s.setup():
                    a = App(app)
                    a.open(new if app == "sheets" else line)
                    want = "Add to Dictionary" if app == "docs" else "add"
                    a.pre = "context: " if app == "docs" else a.pre
                s.need(a.menu(want), f"{app}: a marked word", list(tg())[-20:])
                press(a.pre + want)
                rec(f"{app}: the message says it was not added, and why", says_any(bar, "not added to your dictionary. Your dictionary is full"), bar())
                s.shot(f"{BR}-{app}-refused")
                rec(f"{app}: nothing on the account", words() == [], words())
                if app != "sheets":
                    rec(f"{app}: it is marked again", a.menu(want), list(tg())[-20:])
            return

        if case == "cross":
            def go(app, want):
                with s.setup():
                    a = App(app)
                    a.open()
                    if app == "docs" and want == "add":
                        a.pre, want = "context: ", "Add to Dictionary"
                s.need(a.menu(want), f"{app}: {want} is in the menu", list(tg())[-20:])
                press(a.pre + want)
            go("docs", "add")
            # The first of the two unknown words on the line is the one the menu came for.
            s.need(s.wait_for(lambda: len(words()) == 1, 15), "one word is on the account", words())
            word = words()[0]
            rec("added in Docs", word in (own.lower(), new), word)
            go("slides", "remove")
            rec("Slides knows it: Remove", on_account(), words())
            press("message-bar:action")
            rec("Undo in Slides", on_account(word), words())
            go("kanban", "remove")
            rec("a card knows it: Remove", on_account(), words())
            time.sleep(1)
            go("docs", "add")
            rec("Docs marks it again: Add", on_account(word), words())
            return

        if case == "view":
            with s.setup():
                put(own)
                js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
                a = App("docs")
                a.open()
                s.click_text("mode:dropdown")
                s.click_text("mode:Viewing")
                assert s.wait_for(lambda: s.snapshot("shell.mode") == "viewing", 10), s.snapshot("shell.mode")
                start = a.text()
            s.need(a.menu("remove"), "their own word", list(tg())[-20:])
            press(a.pre + "remove")
            rec("their own dictionary still works", on_account() and says(f"Removed \u201c{own}\u201d"), words())
            press("message-bar:action")
            rec("with Undo", on_account(own), words())
            rec("the document is the same", a.text() == start, a.text())
            return

        if case.startswith("pictures"):
            put(own)
            for app in ("docs", "slides", "kanban", "sheets"):
                for dark in (case.endswith("dark"),):
                    for wide in (1440, 1200):
                        with s.setup():
                            set_theme(s.ctx, dark)
                            pg.set_viewport_size({"width": wide, "height": 800})
                            a = App(app)
                            a.open(new if app == "sheets" else line)
                        look = f"{BR}-{app}-{'dark' if dark else 'light'}-{wide}"
                        s.need(a.menu("dictionary" if app == "sheets" else "remove"), f"{look}: the menu", list(tg())[-15:])
                        s.shot(f"{look}-menu")
                        if app == "sheets":
                            press(a.pre + "add")
                        else:
                            press(a.pre + "remove")
                        time.sleep(0.6)
                        s.shot(f"{look}-message")
                        press("message-bar:action")
                        time.sleep(1)
            rec("pictures made", True)


def says_any(bar, part):
    end = time.time() + 10
    while time.time() < end:
        if part in (bar() or ""):
            return True
        time.sleep(0.3)
    return False


for c in CASES:
    run(c)
print(f"{'PASS' if res and all(res) else 'FAIL'} {sum(res)}/{len(res)}")
sys.exit(0 if res and all(res) else 1)
