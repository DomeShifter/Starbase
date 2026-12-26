#!/usr/bin/env python3
"""Card 634, delivery 1: the person's own words are kept as typed, in one book everywhere.

In SBK_BROWSER (chromium or firefox), each case with a new person of its own:
 sheets   Settings > Spelling: a word with capitals is kept that way, removed, and back as it was with Undo; the word
          "import" can be removed.
 docs     the same window in Docs: capitals, remove, Undo.
 reload   Sheets, the dictionary can't be read: a word added from the cell menu waits, the page is reloaded, and once
          the file is mended the word is on the account with its capitals.
 account  words carry the account they belong to: they are on it when it is signed in again.
 lost     Sheets: the server removes a word but its answer never comes; Undo must put it back on the server as it was.
          Then without a connection a word is added: closing asks nothing, the word waits in the browser, and goes up by
          itself when the connection is back.
 damaged  Docs, the file is damaged: "Start a new dictionary" is there; the damaged file is kept aside byte for byte, and
          the list can be added to again.
 anew     Docs: a word waits in the browser, the account is removed and made anew under the same name: the new one starts
          empty, and what waits for the first one stays as it is.
 noid     Docs, then Sheets: the server doesn't say the account's id. A word that can't be sent is kept nowhere, so
          closing the page asks first.
 old      Sheets, then Docs: words an older version left in the browser without an owner are counted in Settings, and shown
          only after "Show words"; none is added by itself. One is added, one forgotten and put back, the rest forgotten.
          A list belongs to the account that made it. Pictures light and dark.
 back     Sheets: a word that can't be sent is removed and put back with Undo, also while the word itself is still on its
          way: it waits in the browser, is there after a reload, closing asks nothing, and it goes up.
          Put back while its removal is on its way: closing asks until that is answered.
 panel    Docs, the Spelling and grammar panel (F7), its button "Add to dictionary": the word goes to the account as typed,
          its mark is gone and the text is the same; Sheets and Slides, open in other tabs all the time, have it when
          somebody goes back to those tabs.
 slideadd Slides: a word added from the menu of the text while it can't be sent waits under the account's id, and goes up
          as it was typed when the deck is opened again.
 slides   Slides: a dictionary that can't be read is said to be so, never empty; mended, the words are there.
Args: [CASES comma].  Run by starbase-browser-kit."""
import io, json, os, re, secrets, subprocess, sys, time
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig, set_theme

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "sheets,docs,reload,account,anew,noid,old,back,panel,lost,damaged,slides,slideadd").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
PORT = re.search(r":31(\d\d)\b", os.environ.get("SBK_BASE", ""))
BOX = f"sstest{int(PORT[1])}" if PORT else "no-test-server"
CELL = (400, 338)
res = []


def inside(cmd, data=None):
    """A command in the test server's own container (its data only)."""
    r = subprocess.run(["docker", "exec", "-i", BOX, "sh", "-c", cmd], input=data, capture_output=True)
    assert r.returncode == 0, r.stderr.decode()[:200]
    return r.stdout


def picture(s):
    return Image.open(io.BytesIO(s.pg.screenshot())).convert("RGB")


def slide(s):
    """The white page of the open deck, and the part of it the text goes in."""
    im = picture(s)
    px, (w, h) = im.load(), im.size
    at = [(x, y) for y in range(125, min(h, 715), 3) for x in range(240, w, 3) if px[x, y] == (255, 255, 255)]
    x0, y0, x1, y1 = min(a[0] for a in at), min(a[1] for a in at), max(a[0] for a in at), max(a[1] for a in at)
    w, h = x1 - x0, y1 - y0
    return (x0 + w / 2, y0 + 0.336 * h), (int(x0 + 0.125 * w), int(y0 + 0.16 * h), int(x0 + 0.875 * w), int(y0 + 0.51 * h))


def red_word(s):
    """The middle of the first word with a red line under it there, or None."""
    px, (x0, y0, x1, y1) = picture(s).load(), slide(s)[1]
    red = [(x, y) for x in range(x0, x1) for y in range(y0, y1) if px[x, y][0] > 170 and px[x, y][1] < 90 and px[x, y][2] < 90]
    if not red:
        return None
    first = min(red)[0]
    run = [first]
    for x in sorted({r[0] for r in red}):
        if x - run[-1] > 12:
            break
        run.append(x)
    return (run[0] + run[-1]) / 2, min(r[1] for r in red) - 8


def menu_rows(s, before, cx):
    """The rows of the menu that opened since `before`: where to click, top to bottom."""
    after = picture(s)
    a, b, (w, h) = before.load(), after.load(), after.size
    new = [(x, y) for y in range(60, h, 2) for x in range(int(cx), min(w, int(cx) + 260), 2) if sum(abs(a[x, y][i] - b[x, y][i]) for i in range(3)) > 60]
    x0, x1, y0, y1 = min(p[0] for p in new), max(p[0] for p in new), min(p[1] for p in new), max(p[1] for p in new)
    rows = []
    for y in range(y0 + 4, y1 - 2):
        if sum(1 for x in range(x0 + 8, x1 - 8) if sum(b[x, y]) < 330) >= 2:
            if rows and y - rows[-1][-1] < 9:
                rows[-1].append(y)
            else:
                rows.append([y])
    return x0 + 40, [(r[0] + r[-1]) / 2 for r in rows]


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        pg, rq = s.pg, s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:400], flush=True)

        def js(r):
            assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
            return r.json()

        def person(oc, first):
            u, p = first.lower() + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            js(oc.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": first, "password": p}), headers=H))
            return u, p

        spell = lambda k: s.snapshot(f"spell.{k}")
        w = "qq" + "".join(chr(97 + b % 26) for b in secrets.token_bytes(6))
        with s.setup():
            oc = s.b.new_context()
            js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            u, p = person(oc, "Nia")
            other = person(oc, "Oma") if case == "account" else None
            admin = oc
            if case != "anew":
                oc.close()
            s.sign_in(u, p)
        words = lambda: js(rq.get(s.base + "/api/words"))
        put = lambda word: js(rq.post(s.base + "/api/words", data=json.dumps({"word": word}), headers=H))
        file = f"/data/.starsheets/people/{u}.words.json"
        typed = w.capitalize()
        here = lambda: spell("myWords" if case in ("docs", "damaged") else "words") or []

        def settings(ready="spell:new"):
            if case in ("docs", "damaged"):
                s.click_text("menu:File")
                time.sleep(0.4)
            else:
                s.click_xy(71, 44)
                time.sleep(0.5)
            s.click_text("Settings")
            s.click_text("settings:section:spelling")
            s.need_text(ready)

        def add(word):
            s.click_text("spell:new")
            pg.keyboard.type(word, delay=40)
            s.click_text("spell:add")

        if case in ("sheets", "docs"):
            with s.setup():
                s.open(case)
                settings()
            add(typed)
            rec("the word shows as it was typed", s.wait_for(lambda: typed in here(), 15), here())
            kept = lambda: ((words().get("more") or {}).get(w) or {})
            rec("the account keeps it as typed, with the day", s.wait_for(lambda: kept().get("as") == typed and kept().get("added"), 15), words())
            s.shot(f"{BR}-{case}-added")
            before = kept()
            s.click_text(f"spell:remove:{typed}")
            s.need(s.wait_for(lambda: w not in words()["words"], 15), "removed on the account", words())
            s.click_text("spell:undo")
            rec("Undo puts it back as it was", s.wait_for(lambda: kept() and kept() == before, 15), (before, words()))
            if case == "sheets":
                add("import")
                s.need(s.wait_for(lambda: "import" in words()["words"], 15), "import is a word", words())
                s.click_text("spell:remove:import")
                rec("the word import can be removed", s.wait_for(lambda: words()["words"] == [w], 15), words())
            return

        waiting = lambda: pg.evaluate("Object.entries(localStorage).filter(e => e[0].startsWith('starbase.words.'))")
        asks = lambda: pg.evaluate("!window.dispatchEvent(new Event('beforeunload', {cancelable: true}))")
        no_sending = lambda: pg.route(re.compile("/api/words/change"), lambda x: x.abort())

        if case == "anew":
            in_docs = lambda: (s.snapshot("spell.myWords") or [])
            with s.setup():
                s.open("docs")
                settings()
                no_sending()
            add(typed)
            rec("the word stays on the page", s.wait_for(lambda: typed in in_docs(), 15), in_docs())
            before = s.wait_for(waiting, 10)
            rec("it waits under the account's id, not its name", before and before[0][0].startswith("starbase.words.id/") and typed in before[0][1], before)
            with s.setup():
                pg.unroute(re.compile("/api/words/change"))
                r = admin.request.delete(s.base + f"/api/users?username={u}", headers=H)
                assert r.status == 200, (r.status, r.text()[:200])
                js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
                admin.close()
                s.sign_in(u, p)
                s.open("docs")
                settings()
                time.sleep(4)
            rec("the new account starts empty, on the server and on the page", words()["words"] == [] and in_docs() == [], (words(), in_docs()))
            add("hersword")
            kept = pg.evaluate("localStorage.getItem('wordcraft.ui') || ''")
            rec("Docs' own preferences hold no words", kept and typed.lower() not in kept.lower(), kept[:200])
            rec("a word of its own goes up, alone", s.wait_for(lambda: words()["words"] == ["hersword"], 15), words())
            rec("what waits for the other account stays as it is", waiting() == before, (before, waiting()))
            return

        if case == "noid":
            def nameless(x):
                r = x.fetch()
                x.fulfill(response=r, headers={k: v for k, v in r.headers.items() if k.lower() != "x-starbase-account"})
            for app in ("docs", "sheets"):
                shown = lambda: s.snapshot("spell.myWords" if app == "docs" else "spell.words") or []
                with s.setup():
                    pg.route(re.compile("/api/"), nameless)
                    no_sending()
                    s.open(app)
                    case = "docs" if app == "docs" else "sheets"
                    settings()
                rec(f"{app}: nothing to lose, closing asks nothing", not asks())
                add(typed)
                rec(f"{app}: the word is on the page", s.wait_for(lambda: typed in shown(), 15), shown())
                pg.wait_for_timeout(3000)
                rec(f"{app}: it is kept nowhere, so closing asks", asks() and waiting() == [], waiting())
                pg.unroute(re.compile("/api/words/change"))
                rec(f"{app}: it goes up by itself, then closing asks nothing", s.wait_for(lambda: w in words()["words"] and not asks(), 30), words())
                with s.setup():
                    js(rq.post(s.base + "/api/words/remove", data=json.dumps({"word": w}), headers=H))
                    pg.unroute(re.compile("/api/"))
            return

        if case == "old":
            old = lambda: [x for k in ("starsheets_words", "starbase.words.unowned") for x in (pg.evaluate("k => localStorage.getItem(k)", k) or "").split()]
            listed = lambda: sorted(k for k in s.snapshot("targets") if k.startswith("spell:old-") and k != "spell:old-show")

            def press(name):
                """Clicks a button of the section, turned into view inside the pane of the window."""
                x, y = s.snapshot("targets")["settings:scroll"]  # the middle of the pane; it is 440 high in this window
                s.click_text(name, clip=(x - 330, y - 215, x + 330, y + 215))

            for app in ("sheets", "docs"):
                case = app
                with s.setup():
                    put("keptword")
                    s.open(app)
                    if app == "sheets":
                        pg.evaluate("localStorage.setItem('starsheets_words', 'Alphaq\\nbetaq\\ngammaq')")
                    else:  # an earlier version of Docs had them in its preferences, between the account's own
                        pg.evaluate("""() => { const p = JSON.parse(localStorage.getItem('wordcraft.ui') || '{}');
                            p.dictionary = ['Alphaq', 'betaq', 'gammaq', 'keptword']; localStorage.setItem('wordcraft.ui', JSON.stringify(p)); }""")
                    s.open(app)
                    settings()
                    time.sleep(3)
                rec("nothing is added by itself", words()["words"] == ["keptword"] and len(old()) == 3, (words(), old()))
                for dark in (True, False):
                    with s.setup():
                        set_theme(s.ctx, dark)  # the session itself writes "light" on every page it opens
                        s.ensure_theme(dark)
                        s.open(app)
                        settings()
                        time.sleep(3)
                        x, y = s.snapshot("targets")["settings:scroll"]
                        pg.mouse.move(x, y + 150)
                        pg.mouse.wheel(0, 3000)
                        time.sleep(1)
                    look = "dark" if dark else "light"
                    s.shot(f"{BR}-old-{app}-hidden-{look}")
                    rec(f"{look}: only how many, no word to be seen", "spell:old-show" in s.snapshot("targets") and listed() == [], listed())
                    press("spell:old-show")
                    rec(f"{look}: Show words lists them", s.wait_for(lambda: "spell:old-add:Alphaq" in listed(), 10), listed())
                    pg.mouse.wheel(0, 3000)
                    time.sleep(1)
                    s.shot(f"{BR}-old-{app}-shown-{look}")
                press("spell:old-add:Alphaq")
                kept = lambda: ((words().get("more") or {}).get("alphaq") or {}).get("as")
                rec("a word that is added goes to the account as it was", s.wait_for(lambda: kept() == "Alphaq", 15), words())
                rec("and leaves the old list", s.wait_for(lambda: old() == ["betaq", "gammaq"], 10), old())
                nameless_seen = [pg.evaluate("localStorage.getItem('starsheets_words')")]
                press("spell:old-forget:betaq")
                rec("a forgotten word is gone from the browser", s.wait_for(lambda: old() == ["gammaq"], 10), old())
                press("spell:old-undo")
                rec("Undo puts it back", s.wait_for(lambda: sorted(old()) == ["betaq", "gammaq"], 10), old())
                nameless_seen.append(pg.evaluate("localStorage.getItem('starsheets_words')"))
                press("spell:old-forget-all")
                rec("all are forgotten, and none reached the account", s.wait_for(lambda: old() == [], 10) and words()["words"] == ["alphaq", "keptword"], (old(), words()))
                if app == "docs":
                    rec("a list belongs to the account that made it: they stand apart", nameless_seen == [None] * 2, nameless_seen)
                with s.setup():
                    js(rq.post(s.base + "/api/words/remove", data=json.dumps({"word": "alphaq"}), headers=H))
            return

        if case == "back":
            up = lambda word: ((words().get("more") or {}).get(word) or {}).get("as")
            waits = lambda word: word in json.dumps(waiting())
            with s.setup():
                s.open("sheets")
                settings()
                no_sending()
                add(typed)
                assert s.wait_for(lambda: waits(typed) and spell("error"), 15), s.snapshot("spell")
            s.click_text(f"spell:remove:{typed}")
            s.need(s.wait_for(lambda: here() == [] and not waits(typed), 10), "removed: it is not on the page and doesn't wait", (here(), waiting()))
            pg.wait_for_timeout(700)
            s.click_text("spell:undo")
            rec("Undo: the word is on the page and waits in the browser", s.wait_for(lambda: here() == [typed] and waits(typed), 10), (here(), waiting()))
            rec("closing asks nothing", not asks())
            with s.setup():
                s.open("sheets")
                settings()
            rec("it is there after a reload, not yet on the account", s.wait_for(lambda: here() == [typed], 15) and words()["words"] == [], (here(), words()))
            with s.setup():
                pg.unroute(re.compile("/api/words/change"))
            rec("it goes up by itself, as typed", s.wait_for(lambda: up(w) == typed, 40), words())
            # Removed and put back while the word itself is still on its way; its answer never comes.
            held, second = [], "Zz" + w[2:]
            with s.setup():
                pg.route(re.compile("/api/words/change"), lambda x: held.append(x))
                add(second)
                assert s.wait_for(lambda: held, 15), "nothing was sent"
            s.click_text(f"spell:remove:{second}")
            s.need(s.wait_for(lambda: here() == [typed], 10), "the second word is removed", here())
            pg.wait_for_timeout(700)
            s.click_text("spell:undo")
            s.need(s.wait_for(lambda: second in here(), 10), "and put back", here())
            held[0].abort()
            pg.wait_for_timeout(1000)
            rec("on its way when it was removed and put back: it still waits", second in here() and waits(second) and not asks(), (here(), waiting()))
            with s.setup():
                pg.unroute(re.compile("/api/words/change"))
                for x in held[1:]:
                    x.abort()
            rec("and goes up by itself", s.wait_for(lambda: up(second.lower()) == second, 40), words())
            # The removal itself is still on its way when the word is put back: it may arrive last, so closing asks.
            late = []
            with s.setup():
                s.need(s.wait_for(lambda: not asks(), 20), "all is sent")
                pg.route(re.compile("/api/words/change"), lambda x: x.continue_() if late else late.append(x))  # only the removal is held
            s.click_text(f"spell:remove:{second}")
            s.need(s.wait_for(lambda: late and second not in here(), 15), "its removal is on its way", here())
            pg.wait_for_timeout(700)
            s.click_text("spell:undo")
            rec("put back while its removal is on its way: closing asks", s.wait_for(lambda: second in here(), 10) and asks(), here())
            with s.setup():
                late[0].continue_()
            rec("then it is on the account again, and closing asks nothing",
                s.wait_for(lambda: not asks() and up(second.lower()) == second, 40) and second in here(), words())
            return

        if case == "panel":
            panel = lambda: s.snapshot("shell.spelling.view") or {}
            with s.setup():
                sheets, docs = pg, s.ctx.new_page()
                s.open("sheets")
                settings()  # Sheets reads the list when it first needs it
                assert s.wait_for(lambda: spell("source") == "Server", 30), s.snapshot("spell")
                s.key("Escape")
                deck = s.pg = s.ctx.new_page()
                s.open("slides")
                assert s.wait_for(lambda: s.snapshot("spelling.dictionary") and s.snapshot("spelling.kept") == "Server", 40), s.snapshot("spelling")
                s.pg = docs
                s.open("docs")
                assert s.wait_for(lambda: spell("dictionary") == "ready" and spell("load") == "ok", 40), s.snapshot("spell")
                s.hook("text.insert", text=f"The {typed} cat. A {typed} dog.")
                s.hook("caret.docStart")
                s.click_xy(640, 700, name="the page")
                s.hook("caret.docStart")
                text = s.snapshot("text")
                assert text.count(typed) == 2, text
                s.key("F7")
                assert s.wait_for(lambda: panel().get("words") == typed, 20), s.snapshot("shell.spelling")
                assert typed in spell("misspelled"), spell("misspelled")
                assert words()["words"] == [], words()
            s.shot(f"{BR}-panel-before")
            s.click_text("spelling:add")
            rec("the panel's Add to dictionary: the account has it as typed",
                s.wait_for(lambda: ((words().get("more") or {}).get(w) or {}).get("as") == typed, 20), words())
            rec("both marks are gone, nothing is left to look at",
                s.wait_for(lambda: panel().get("is") == "finished" and typed not in spell("misspelled"), 15), (s.snapshot("shell.spelling"), spell("misspelled")))
            rec("the text is the same", s.snapshot("text") == text, s.snapshot("text"))
            rec("Docs lists it as typed", (spell("myWords") or []) == [typed], spell("myWords"))
            s.shot(f"{BR}-panel-after")
            for tab, hook, mine in ((sheets, "starsheets", "spell.words"), (deck, "starslides", "spelling.myWords")):
                with s.setup():
                    s.pg, s.hookname = tab, hook
                    tab.bring_to_front()
                    s.need(s.snapshot(mine) == [], "the tab doesn't know the word yet", s.snapshot(mine))
                    # Playwright's pages always believe they have the focus. It is taken away with the events of leaving
                    # a tab (an idle page listens to these, not to the element's own blur), and given back with a real click.
                    tab.evaluate("""() => { document.activeElement && document.activeElement.blur();
                        window.dispatchEvent(new Event('blur')); document.dispatchEvent(new Event('visibilitychange')); }""")
                    time.sleep(1.5)
                    s.click_xy(640, 500)
                rec(f"{hook} in another tab has it, without a reload", s.wait_for(lambda: s.snapshot(mine) == [typed], 15), s.snapshot(mine))
            return

        if case == "slideadd":
            state = lambda k: s.snapshot(f"spelling.{k}")
            with s.setup():
                s.open("slides")
                assert s.wait_for(lambda: state("dictionary") and state("kept") == "Server", 40), s.snapshot("spelling")
                time.sleep(3)
                no_sending()
                s.click_text("menu:Insert")
                time.sleep(0.5)
                s.click_text("item:Text box")
                _, (x0, y0, x1, y1) = slide(s)
                pg.mouse.move(x0 + 30, y0 + 40)
                pg.mouse.down()
                pg.mouse.move(x0 + 300, y0 + 90, steps=5)
                pg.mouse.move(x1 - 60, y1 - 60, steps=5)
                pg.mouse.up()
                time.sleep(1)
                pg.keyboard.type(f"colour {typed}", delay=60)
                s.key("Home")
                s.wait_for(lambda: red_word(s), 15)
                s.shot(f"{BR}-slides-typed")
                s.need(red_word(s), "the word has a red line", s.snapshot("spelling"))
                at, before = red_word(s), picture(s)
            s.right_click_xy(*at)
            time.sleep(1)
            s.shot(f"{BR}-slides-menu")
            mx, rows = menu_rows(s, before, at[0])
            print(f"menu rows {len(rows)}", flush=True)
            s.click_xy(mx, rows[len(rows) - 9])
            rec("the word is in the list of the page as typed", s.wait_for(lambda: state("myWords") == [typed], 10), s.snapshot("spelling"))
            there = s.wait_for(waiting, 10)
            rec("it waits under the account's id", there and there[0][0].startswith("starbase.words.id/") and typed in there[0][1], there)
            rec("nothing went up", words()["words"] == [], words())
            with s.setup():
                pg.unroute(re.compile("/api/words/change"))
                s.open("slides")
            rec("opened again: it goes up as typed", s.wait_for(lambda: ((words().get("more") or {}).get(w) or {}).get("as") == typed, 40), words())
            rec("and waits no more", s.wait_for(lambda: waiting() == [], 10), waiting())
            return

        if case == "lost":
            kept = lambda: ((words().get("more") or {}).get("kept") or {})
            with s.setup():
                s.open("sheets")
                settings()
                add("Kept")
                assert s.wait_for(lambda: kept().get("as") == "Kept", 15), words()
                before, gone = kept(), []

                def lose(x):
                    if x.request.method != "GET" and not gone:
                        x.fetch()
                        gone.append(1)
                        return x.abort()
                    x.continue_()
                pg.route(re.compile("/api/words"), lose)
            s.click_text("spell:remove:Kept")
            s.need(s.wait_for(lambda: gone and words()["words"] == [], 15), "the server took the word out, the page never heard", words())
            s.need(s.wait_for(lambda: spell("error") is None and here() == [] and spell("source") == "Server", 15), "the page has looked again", s.snapshot("spell"))
            pg.wait_for_timeout(700)
            s.click_text("spell:undo")
            rec("Undo puts it back as it was", s.wait_for(lambda: kept() == before, 20), (before, words()))
            with s.setup():
                pg.unroute(re.compile("/api/words"))
                s.ctx.set_offline(True)
            add(typed)
            pg.wait_for_timeout(4000)
            rec("without a connection the word stays on the page", typed in here(), here())
            waits = pg.evaluate("Object.entries(localStorage).filter(e => e[0].startsWith('starbase.words.')).map(e => e[1]).join()")
            rec("it waits in this browser", typed in waits, waits)
            rec("so closing the page asks nothing", not asks())
            s.shot(f"{BR}-lost-offline")
            s.ctx.set_offline(False)
            rec("the connection is back: it goes up by itself", s.wait_for(lambda: w in words()["words"], 15), words())
            return

        if case == "damaged":
            with s.setup():
                put("keptword")
                broken = inside(f"cat {file}")[:-6]
                inside(f"cat > {file}", broken)
                s.open("docs")
                settings("spell:start-new")
            pg.wait_for_timeout(700)
            s.shot(f"{BR}-damaged")
            rec("nothing was touched yet", inside(f"cat {file}") == broken and not inside(f"ls {file}.damaged-* 2>/dev/null || true"))
            s.click_text("spell:start-new")
            s.need_text("spell:new")
            rec("the damaged file is kept aside, every byte", inside(f"cat {file}.damaged-*") == broken, inside(f"ls /data/.starsheets/people"))
            pg.wait_for_timeout(700)
            add(typed)
            rec("the new dictionary takes words", s.wait_for(lambda: ((words().get("more") or {}).get(w) or {}).get("as") == typed, 15), words())
            s.shot(f"{BR}-damaged-new")
            return

        if case == "slides":
            put("keptword")
            whole = inside(f"cat {file}")
            state = lambda k: s.snapshot(f"spelling.{k}")
            with s.setup():
                inside(f"cat > {file}", whole[:-6])
                s.open("slides")
                s.wait_for(lambda: state("dictionary"), 40)
                time.sleep(2)
            rec("the list could not be read, it is not empty", state("kept") == "Unread", s.snapshot("spelling"))
            with s.setup():
                inside(f"cat > {file}", whole)
                s.open("slides")
            rec("mended: the words are there", s.wait_for(lambda: state("myWords") == ["keptword"], 40), s.snapshot("spelling"))
            return

        word = "Wrld" if case == "account" else "wrld"
        with s.setup():
            put("keptword")
            whole = inside(f"cat {file}")
            s.open("sheets")
            settings()
            assert s.wait_for(lambda: here() == ["keptword"], 20), s.snapshot("spell")
        if case == "account":
            with s.setup():
                r = rq.post(s.base + "/api/login", data=json.dumps({"username": other[0], "password": other[1]}), headers=H)
                js(r)
            add(word)
            time.sleep(4)
            rec("the other account's list is as it was", words()["words"] == [], words())
            s.shot(f"{BR}-account")
            with s.setup():
                js(rq.post(s.base + "/api/login", data=json.dumps({"username": u, "password": p}), headers=H))
                s.open("sheets")
                settings()
            rec("back in the own account the word is there as typed", s.wait_for(lambda: ((words().get("more") or {}).get("wrld") or {}).get("as") == word, 25), words())
            return
        with s.setup():
            inside(f"cat > {file}", whole[:-6])
        add(typed)
        time.sleep(3)
        rec("the word stays on the page", typed in here(), here())
        with s.setup():
            s.open("sheets")
            time.sleep(1)
            inside(f"cat > {file}", whole)
            s.open("sheets")
            settings()
        rec("after a reload it goes up as typed", s.wait_for(lambda: ((words().get("more") or {}).get(w) or {}).get("as") == typed, 25), words())
        rec("and the old word is still there", "keptword" in words()["words"], words())


broken = None
for c in CASES:
    try:
        run(c)
    except Exception as e:  # the other cases still run; the first one's fault ends the script
        print(f"STOPPED [{BR}] {c}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        broken = broken or e
    Session._open = False
if broken:
    raise broken
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
