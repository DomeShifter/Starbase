#!/usr/bin/env python3
"""Card 634, delivery 2: the window "My dictionary", with a real mouse and keyboard.

In SBK_BROWSER (chromium or firefox), each case with a new person of its own, in Sheets and in Docs:
 find     Typing finds, Enter there adds nothing; what isn't there can be added with its button.
 change   Double-click and F2; into a word that is there, and Undo; Escape leaves the word as it was; the account agrees.
 several  Click, Shift+click, Delete and Ctrl+Z; words out of sight are asked about; Find ends the choice.
 keys     None of the keys reaches the document; Escape closes one thing at a time.
 order    A key and a click before the page can draw again: what came first is done first. A double-click on a bin removes one word.
 two      Two pages of one account change the list at the same time: both keep what they did.
 files    Export downloads the words; importing that file again adds nothing; another file adds, and Undo takes it back.
          A file that is too large is not read, and one the browser can't read is said to be so.
 unread   The list can't be read: that is said, no word is changed, and Try again shows them.
 offline  Without a connection a word is added, changed and removed: that is said, closing asks, and all of it arrives by itself.
 signed   Signed out while the window is open: what is changed is kept and said, and arrives after signing in again.
          Nobody signed in from the start: words are only on the page, that is said, and closing asks.
 long     A word as long as allowed: found, changed, removed, Undo; and a word added in a low browser window.
 big      5,000 words: how long a frame takes while scrolling, typing in Find and choosing all, next to 12 words; how long
          opening the window and removing 1,111 words take.
 pictures Light and dark, 1200 and 1440 wide: the list, chosen words, a word being changed, nothing found, empty.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, set_theme
sys.path.insert(0, str(Path(__file__).resolve().parent))
import my_dictionary as D

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "find,change,several,keys,order,two,files,unread,offline,signed,long,big,pictures").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
TWELVE = ["Ambleside", "egui", "Fenwick", "kanban", "NHS", "node", "Okonkwo", "Penrith", "psychoeducation", "starbase", "Szymborska", "Zotero"]
res = []


def run(case, app):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        pg, rq = s.pg, s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case} {app}: {what}", "" if ok else str(d)[:400], flush=True)

        def js(r):
            assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
            return r.json()

        with s.setup():
            oc = s.b.new_context()
            js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            u, p = "nia" + secrets.token_hex(4), "pw-" + secrets.token_hex(8)
            js(oc.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
            oc.close()
            s.sign_in(u, p)

        def seed(words):
            js(rq.post(s.base + "/api/words/change", data=json.dumps({"for": u, "remove": [], "add": [{"as": w} for w in words]}), headers=H))

        def kept():
            a = js(rq.get(s.base + "/api/words"))
            return sorted((a["more"].get(w) or {}).get("as", w) for w in a["words"])

        def state(k=None):
            st = s.snapshot("spell.myDictionary" if app == "docs" else "spell.dictionary") or {}
            return st.get(k) if k else st

        def settings():
            if app == "docs":
                s.click_text("menu:File")
            else:
                s.click_xy(71, 44)
            time.sleep(0.5)
            s.click_text("Settings")
            s.click_text("settings:section:spelling")

        def window(words, ready="dict:row:"):
            with s.setup():
                seed(words)
                s.open(app)
                settings()
                D.open_window(s)
                if words:
                    assert s.wait_for(lambda: state("first"), 20), state()

        typed = lambda t: (pg.keyboard.type(t, delay=40), time.sleep(0.4))
        is_kept = lambda words: s.wait_for(lambda: kept() == sorted(words), 15)

        if case == "find":
            window(TWELVE)
            typed("zym")
            rec("it finds inside a word, whatever the capitals", state("first") == ["Szymborska"], state())
            s.key("Return")
            typed("x")
            s.key("Return")
            time.sleep(1)
            rec("Enter in Find adds nothing", kept() == sorted(TWELVE) and state("shown") == 0, (kept(), state()))
            s.click_text("dict:add-found")
            rec("the button adds the word", is_kept(TWELVE + ["zymx"]), kept())
            s.shot(f"{BR}-{app}-find")

        if case == "change":
            window(["Fenwik", "Fenwick", "kita"])
            s.double_click_text("dict:row:kita")
            s.need(state("line") == "kita", "the line opens", state())
            s.key("ctrl+a")
            typed("Kita")
            s.key("Return")
            rec("only the capitals", is_kept(["Fenwik", "Fenwick", "Kita"]), kept())
            s.click_text("dict:row:Fenwik")
            s.key("F2")
            typed("s")
            s.key("Escape")
            time.sleep(1)
            rec("Escape leaves the word as it was", kept() == ["Fenwick", "Fenwik", "Kita"] and state("open") and state("line") is None, (kept(), state()))
            s.key("F2")
            s.key("ctrl+a")
            typed("fenwick")
            s.key("Return")
            rec("into a word that is there: one word", is_kept(["Fenwick", "Kita"]), (kept(), state()))
            s.shot(f"{BR}-{app}-merged")
            D.undo(s)
            rec("Undo brings back exactly that one", is_kept(["Fenwick", "Fenwik", "Kita"]), kept())

        if case == "several":
            many = [f"qword{i:03}" for i in range(80)]
            window(many)
            s.click_text("dict:row:qword001")
            rec("a click only marks", state("mark") == "qword001" and not state("choosing"), state())
            subprocess.run(["xdotool", "keydown", "shift"])
            s.click_text("dict:row:qword004")
            subprocess.run(["xdotool", "keyup", "shift"])
            rec("Shift+click chooses all between", state("picked") == many[1:5], state())
            s.key("Delete")
            rec("they are removed at once", is_kept(many[:1] + many[5:]), len(kept()))
            s.key("ctrl+z")
            rec("Ctrl+Z brings back all four", is_kept(many), len(kept()))
            s.key("ctrl+a")
            s.key("Delete")
            rec("words out of sight: it asks", s.wait_for(lambda: state("asking") == 80, 5) and len(kept()) == 80, state())
            s.shot(f"{BR}-{app}-asks")
            s.click_text("dict:ask-remove")
            rec("then removes them all", is_kept([]), len(kept()))
            D.undo(s)
            rec("and Undo brings back all 80", is_kept(many), len(kept()))
            s.key("ctrl+a")
            s.click_text("dict:find")
            typed("07")
            rec("Find ends the choice", state("pickedCount") == 0 and not state("choosing") and state("shown") == 11, state())

        if case == "keys":
            window(TWELVE)
            text = (lambda: s.snapshot("text")) if app == "docs" else (lambda: s.snapshot("cell.input"))
            before = text()
            s.click_text("dict:row:egui")
            for k in ("Delete", "ctrl+z", "Down", "Home", "End", "Page_Up", "F2", "x", "Return", "ctrl+a", "Delete", "space", "Escape"):
                s.key(k, settle=0.3)
            if state("choosing"):
                s.key("Escape")
            s.click_text("dict:more")
            s.key("Escape")
            rec("Escape closes the menu alone", state("open") and "dict:export" not in s.snapshot("targets"), state())
            s.key("Escape")
            if state("open"):
                s.key("Escape")
            rec("then the window, and Settings stays", not state("open") and "spell:dictionary" in s.snapshot("targets"), state())
            s.key("Escape")
            time.sleep(1)
            rec("then Settings", "spell:dictionary" not in s.snapshot("targets"))
            rec("none of it reached the document", text() == before, (before, text()))

        if case == "order":
            window(["alpha", "beta", "delta", "gamma"])
            pg.evaluate("""() => { let frame = 0; const f = () => { frame++; requestAnimationFrame(f); }; f(); window.__at = {};
                for (const e of ["keydown", "pointerup"]) window.addEventListener(e, () => window.__at[e] = frame, true); }""")

            def together(target, *does):
                """The pointer is on `target`; the page stands still while the key and the click come."""
                x, y = s.snapshot("targets")[target][:2]
                s._at(x, y, target)
                time.sleep(0.4)
                pg.evaluate("() => { window.__at = {}; setTimeout(() => { const t = performance.now(); while (performance.now() - t < 1500); }, 100); }")
                time.sleep(0.4)
                subprocess.run(["xdotool", *does], check=True)
                time.sleep(2)
                at = pg.evaluate("window.__at")
                # Every press and release ends a frame in a browser, so the release may count as the next one.
                s.need("keydown" in at and abs(at.get("pointerup", -9) - at["keydown"]) <= 1, "INVALID: the key and the click were not together", at)

            s.click_text("dict:row:alpha")
            together("dict:row:gamma", "key", "Delete", "click", "1")
            rec("Delete, then a click on another word: only the marked one goes", is_kept(["beta", "delta", "gamma"]) and state("mark") == "gamma", (kept(), state()))
            s.click_text("dict:row:beta")
            together("dict:row:gamma", "click", "1", "key", "Delete")
            rec("a click, then Delete: the clicked one goes", is_kept(["beta", "delta"]), (kept(), state()))
            s.click_text("dict:add")
            typed("omega")
            together("dict:cancel", "key", "Return", "click", "1")
            rec("Enter, then a click on Cancel: the word is added", is_kept(["beta", "delta", "omega"]) and state("line") is None, (kept(), state()))
            s.click_text("dict:add")
            typed("sigma")
            together("dict:cancel", "key", "Escape", "click", "1")
            rec("Escape, then a click on Cancel: the line closes, the window stays", state("open") and state("line") is None, state())
            time.sleep(1)
            D.over(s, "beta")
            s.double_click_text("dict:delete:beta")
            time.sleep(1)
            rec("a double-click on a bin removes one word", kept() == ["delta", "omega"], (kept(), state()))

        if case == "two":
            window(["alpha", "beta", "gamma"])
            with s.setup():
                first, second = pg, s.ctx.new_page()
                s.pg = second
                s.open(app)
                settings()
                D.open_window(s)
                s.pg = first
                first.bring_to_front()
            # One page's change is on its way while the other one makes its own.
            held = []
            first.route(re.compile("/api/words/change"), lambda x: held.append(x))
            s.click_text("dict:row:beta")
            s.key("Delete")
            s.need(s.wait_for(lambda: held, 10), "the first change is on its way")
            s.pg = second
            second.bring_to_front()
            D.add(s, "Delta")
            s.click_text("dict:row:alpha")
            s.key("F2")
            s.key("ctrl+a")
            second.keyboard.type("Alpine", delay=40)
            s.key("Return")
            s.need(is_kept(["Alpine", "Delta", "beta", "gamma"]), "the second page's changes are kept", kept())
            first.route(re.compile("/api/words/change"), lambda x: x.continue_())
            held[0].continue_()
            rec("both pages keep what they did", is_kept(["Alpine", "Delta", "gamma"]), kept())
            s.pg = first
            first.bring_to_front()
            rec("and the first one shows it", s.wait_for(lambda: sorted(state("first") or []) == ["Alpine", "Delta", "gamma"], 15), state())
            s.key("ctrl+z")
            rec("its Undo brings back its own word alone", is_kept(["Alpine", "Delta", "beta", "gamma"]), kept())

        if case == "files":
            window(TWELVE)
            s.click_text("dict:more")
            with pg.expect_download(timeout=20000) as d:
                s.click_text("dict:export")
            f = Path(d.value.path()).read_bytes()
            rec("the file has every word, one on a line", sorted(f.decode().split()) == sorted(TWELVE) and d.value.suggested_filename == "my-dictionary.txt", f)

            def load(name, data):
                s.click_text("dict:more")
                with pg.expect_file_chooser(timeout=20000) as fc:
                    s.click_text("dict:import")
                fc.value.set_files([{"name": name, "mimeType": "text/plain", "buffer": data}])
                time.sleep(1.5)
            load("my-dictionary.txt", f)
            rec("the same file again adds nothing", (state("bar") or "").startswith("No words were added.") and kept() == sorted(TWELVE), state())
            load("other.dic", "\ufeff3\nKraków/S\nnhs\nZoë\n".encode("utf-16-le"))
            rec("another one adds what is new", is_kept(TWELVE + ["Kraków", "Zoë"]), (kept(), state()))
            rec("and says so", state("bar") == "Added 2 words. 1 was already there.", state())
            s.shot(f"{BR}-{app}-import")
            D.undo(s)
            rec("Undo takes them back", is_kept(TWELVE), kept())
            pg.evaluate("""() => { window.__reads = 0; const real = Blob.prototype.arrayBuffer;
                Blob.prototype.arrayBuffer = function () { window.__reads++; return window.__broken ? Promise.reject(new Error("gone")) : real.call(this); }; }""")
            load("large.txt", b"word " * (21 << 18))
            rec("a file that is too large is said to be so, and not read", state("bar") == "Nothing was imported. The file is too large." and pg.evaluate("window.__reads") == 0,
                (state(), pg.evaluate("window.__reads")))
            pg.evaluate("window.__broken = true")
            load("gone.txt", b"word")
            rec("so is one that can't be read", state("bar") == "Nothing was imported. The file could not be read." and pg.evaluate("window.__reads") == 1,
                (state(), pg.evaluate("window.__reads")))
            pg.evaluate("window.__broken = false")
            load("small.txt", b"Kowalska")
            rec("and the next file is taken", is_kept(TWELVE + ["Kowalska"]) and pg.evaluate("window.__reads") == 2, (kept(), state()))

        if case == "unread":
            with s.setup():
                seed(TWELVE)
                s.open(app)
                pg.route(re.compile("/api/words"), lambda x: x.fulfill(status=500, body="{}"))
                s.open(app)
                settings()
                D.open_window(s, "dict:retry")
            s.shot(f"{BR}-{app}-unread")
            rec("no list, and nothing that says it is empty", state("shown") == 0 and "dict:import" not in s.snapshot("targets"), state())
            for k in ("ctrl+a", "Delete", "x", "Return"):
                s.key(k, settle=0.3)
            pg.unroute(re.compile("/api/words"))
            s.click_text("dict:retry")
            rec("Try again shows the words", s.wait_for(lambda: state("shown") == 12, 15) and kept() == sorted(TWELVE), (state(), kept()))

        asks = lambda: pg.evaluate("!window.dispatchEvent(new Event('beforeunload', {cancelable: true}))")

        def three_changes():
            """Adds Žofie, spells egui as Éowyn, removes node."""
            D.add(s, "Žofie")
            s.key("Home")
            s.click_text("dict:row:egui")
            s.key("F2")
            s.key("ctrl+a")
            typed("Éowyn")
            s.key("Return")
            s.click_text("dict:row:node")
            s.key("Delete")
        changed = [w for w in TWELVE if w not in ("egui", "node")] + ["Žofie", "Éowyn"]

        if case == "offline":
            window(TWELVE)
            s.ctx.set_offline(True)
            three_changes()
            time.sleep(4)
            s.shot(f"{BR}-{app}-offline")
            rec("the words show as they were changed", state("shown") == 12 and "Éowyn" in state("first"), state())
            rec("closing the page asks first", asks())
            s.ctx.set_offline(False)
            rec("with the connection back all of it arrives by itself", is_kept(changed), kept())
            rec("then closing asks nothing", s.wait_for(lambda: not asks(), 10))
            D.undo(s)
            rec("Undo brings back the removed word", is_kept(changed + ["node"]), kept())

        if case == "signed":
            window(TWELVE)
            cookies = s.ctx.cookies()
            s.ctx.clear_cookies()
            three_changes()
            time.sleep(4)
            s.shot(f"{BR}-{app}-signed-out")
            rec("the words show as they were changed", state("shown") == 12 and "Éowyn" in state("first"), state())
            rec("closing the page asks first", asks())
            s.ctx.add_cookies(cookies)
            if "dict:retry" in s.snapshot("targets"):
                s.click_text("dict:retry")
            rec("signed in again: all of it arrives", is_kept(changed), kept())
            with s.setup():

                def nameless(x):
                    """No reply says whose page this is, and the words are nobody's."""
                    if "/api/words" in x.request.url:
                        return x.fulfill(status=401, body="{}")
                    r = x.fetch()
                    x.fulfill(response=r, headers={k: v for k, v in r.headers.items() if not k.startswith(("x-starbase-", "content-encoding", "content-length"))})
                pg.route(re.compile("/api/"), nameless)
                s.open(app)
                settings()
                D.open_window(s)
                time.sleep(1)
            s.shot(f"{BR}-{app}-nobody")
            D.add(s, "Žofie")
            time.sleep(1)
            s.shot(f"{BR}-{app}-nobody-word")
            print("INFO", state(), "asks:", asks(), flush=True)
            rec("nobody is signed in: closing the page asks first", asks())

        if case == "long":
            long = "pneumono" * 8
            window(TWELVE + [long])
            typed("pneu")
            rec("Find finds the long word", state("first") == [long], state())
            D.over(s, long)
            s.shot(f"{BR}-{app}-long")
            s.click_text(f"dict:row:{long}")
            s.key("F2")
            s.shot(f"{BR}-{app}-long-changing")
            s.key("Escape")
            s.key("Delete")
            rec("the long word is removed", is_kept(TWELVE), kept())
            s.shot(f"{BR}-{app}-long-removed")
            D.undo(s)
            rec("Undo brings it back", is_kept(TWELVE + [long]), kept())
            pg.set_viewport_size({"width": 1000, "height": 480})
            D.add(s, "Žofie")
            rec("in a low window a word is added", is_kept(TWELVE + [long, "Žofie"]), kept())
            s.shot(f"{BR}-{app}-low")
            s.key("Escape")
            rec("Escape closes the window, and Settings stays", not state("open") and "settings:close" in s.snapshot("targets"), state())

        if case == "big":
            many = [f"{a}{b}{c}word{i}" for i, (a, b, c) in enumerate((chr(97 + n % 26), chr(97 + n // 26 % 26), chr(97 + n * 7 % 26)) for n in range(5000))]
            pg.add_init_script("""window.__gaps = []; (() => { let last = 0; const f = t => { if (last) window.__gaps.push(t - last); last = t; requestAnimationFrame(f); };
                requestAnimationFrame(f); })();""")

            def measure(what, act):
                pg.evaluate("window.__gaps.length = 0")
                act()
                g = sorted(pg.evaluate("window.__gaps"))
                out = (g[len(g) // 2], g[int(len(g) * 0.95)], g[-1])
                print(f"TIME [{BR}] {app} {n} words, {what}: frame median {out[0]:.0f} ms, 95% {out[1]:.0f} ms, longest {out[2]:.0f} ms ({len(g)} frames)", flush=True)
                return out
            slow = {}
            for n, words in ((12, TWELVE), (5000, many[:5000 - 12])):
                with s.setup():
                    seed(words)
                    s.open(app)
                    settings()
                    pg.evaluate("window.__gaps.length = 0")
                    t0 = time.time()
                    s.click_text("spell:dictionary", settle=0)
                    t1 = time.time()
                    assert s.wait_for(lambda: state("shown") == n, 30, every=0.02), state()
                    print(f"TIME [{BR}] {app} {n} words, opening: shown {1000 * (time.time() - t1):.0f} ms after the click (click itself {1000 * (t1 - t0):.0f} ms), "
                          f"longest frame {max(pg.evaluate('window.__gaps')):.0f} ms", flush=True)
                    time.sleep(1)
                    x, y = s.snapshot("targets")["dict:list"][:2]
                    pg.mouse.move(x, y)

                def scroll():
                    for i in range(40):
                        pg.mouse.wheel(0, 700 if i < 30 else -900)
                        time.sleep(0.03)
                slow[n] = [measure("scrolling", scroll)]
                s.click_text("dict:find")
                slow[n].append(measure("typing in Find", lambda: (pg.keyboard.type("word12", delay=60), time.sleep(0.3))))
                s.key("ctrl+a")
                s.key("BackSpace")
                s.key("Escape")
                slow[n].append(measure("choosing all", lambda: (pg.keyboard.press("Control+a"), time.sleep(0.5))))
            rec("with 5,000 words a frame takes hardly longer than with 12", all(b[1] < a[1] + 60 for a, b in zip(slow[12], slow[5000])), slow)
            s.shot(f"{BR}-{app}-big")
            s.key("Escape")
            s.click_text("dict:find")
            typed("word1")
            some = [w for w in many[:5000 - 12] if "word1" in w]
            s.need(s.wait_for(lambda: state("shown") == len(some), 10), f"Find shows {len(some)}", state())
            s.key("Down")
            s.key("ctrl+a")
            s.key("Delete")
            s.need(s.wait_for(lambda: state("asking") == len(some), 5), "it asks", state())
            pg.evaluate("window.__gaps.length = 0")
            t0 = time.time()
            s.click_text("dict:ask-remove", settle=0)
            t1 = time.time()
            s.need(s.wait_for(lambda: state("shown") == 0, 20, every=0.02), "they are gone from the list", state())
            t2 = time.time()
            s.need(s.wait_for(lambda: len(kept()) == 5000 - len(some), 30, every=0.1), "and from the account", len(kept()))
            print(f"TIME [{BR}] {app} removing {len(some)} of 5000: gone {1000 * (t2 - t1):.0f} ms after the click, on the account {1000 * (time.time() - t1):.0f} ms, "
                  f"longest frame {max(pg.evaluate('window.__gaps')):.0f} ms", flush=True)
            D.undo(s)
            rec("Undo brings all of them back", s.wait_for(lambda: len(kept()) == 5000, 30), len(kept()))

        if case == "pictures":
            for dark in (False, True):
                look = "dark" if dark else "light"
                with s.setup():
                    set_theme(s.ctx, dark)
                    s.theme = look
                    js(rq.post(s.base + "/api/words/change", data=json.dumps({"for": u, "remove": TWELVE, "add": []}), headers=H))
                for width in (1200, 1440):
                    pic = lambda name: (time.sleep(0.6), s.shot(f"{BR}-{app}-{look}-{width}-{name}"))
                    with s.setup():
                        pg.set_viewport_size({"width": width, "height": 800})
                        js(rq.post(s.base + "/api/words/change", data=json.dumps({"for": u, "remove": TWELVE, "add": []}), headers=H))
                        s.open(app)
                        settings()
                        D.open_window(s)
                        pic("empty")
                        seed(TWELVE)
                        s.open(app)
                        settings()
                        time.sleep(2)
                        pic("settings")
                        D.open_window(s)
                        assert s.wait_for(lambda: state("shown") == 12, 15), state()
                        # The pictures need places, not a real pointer: the wide page is wider than the screen's window.
                        at = lambda t: s.snapshot("targets")[t][:2]
                        pg.mouse.move(*at("dict:row:Fenwick"))
                        pic("list")
                        pg.mouse.click(*at("dict:row:kanban"))
                        pg.keyboard.down("Control")
                        pg.mouse.click(*at("dict:row:node"))
                        pg.keyboard.up("Control")
                        pic("chosen")
                        pg.keyboard.press("Escape")
                        pg.mouse.click(*at("dict:row:Penrith"))
                        pg.keyboard.press("F2")
                        pic("changing")
                        pg.keyboard.press("Escape")
                        pg.keyboard.press("Delete")
                        pic("removed")
                        pg.mouse.click(*at("dict:sort"))
                        pic("order")
                        pg.keyboard.press("Escape")
                        pg.mouse.click(*at("dict:add"))
                        pg.keyboard.type("nhs")
                        pg.keyboard.press("Enter")
                        pic("adding")
                        pg.keyboard.press("Escape")
                        pg.mouse.click(*at("dict:find"))
                        pg.keyboard.type("Kowalska")
                        pic("not-found")
            rec("the pictures are made", True)


broken = None
for c in CASES:
    c, _, only = c.partition(":")
    for app in [only] if only else ["sheets"] if c == "big" else ["sheets", "docs"]:
        try:
            run(c, app)
        except Exception as e:  # the other cases still run; the first one's fault ends the script
            print(f"STOPPED [{BR}] {c} {app}: {type(e).__name__}: {str(e)[:300]}", flush=True)
            broken = broken or e
        Session._open = False
if broken:
    raise broken
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
