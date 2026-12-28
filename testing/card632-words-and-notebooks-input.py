#!/usr/bin/env python3
"""Card 632: a save never loses the person's own words or a notebook.

In SBK_BROWSER (chromium or firefox), each case with a new person of its own:
 order     Sheets, Settings > Spelling: a word is added and removed while the adding is still on its way (slow network):
           on the server it must be gone. Before card 632 both were sent at once and the word came back.
 import    the word "import", taken out again, and a word after it still goes up.
 persons   words kept in the browser carry the account they belong to: they go up when that account is back. A list from
           before without a name on it stays where it is.
 account   words waiting in the browser go by account, not by username.
 docsfull  Docs: why a word could not be kept shows on the message bar.
 damaged   the dictionary file on the server is cut off. Sheets: "Add to dictionary" says why it didn't work, the file
           keeps every byte; mended, the old words are there and the new one joins them.
 docs      the same file, Docs: its list is "could not be read", never empty, and the file keeps every byte.
 lost      Sheets, Settings > Spelling: a word is removed and the answer gets lost although the server did it; Undo must put
           it back on the server too. Then the connection goes: a word added now waits in this browser, and
           goes up by itself when the connection is back.
 lostdocs  the same in Docs.
 notebook  two people with one notebook open: B saves, then A presses Done. both texts are on the server and on
           A's page, one of them in a copy beside the note (card 700).
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig
sys.path.insert(0, str(Path(__file__).resolve().parent))
import my_dictionary as D

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "order,import,persons,account,damaged,docs,lost,lostdocs,docsfull,notebook").split(",")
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
            admin = oc
            other = person(oc, "Oma") if case in ("notebook", "persons") else None
            if case != "account":
                oc.close()
            s.sign_in(u, p)
        if case == "notebook":
            return notebook(s, rec, js, other, w)
        on_server = lambda: js(rq.get(s.base + "/api/words"))["words"]
        put = lambda word: js(rq.post(s.base + "/api/words", data=json.dumps({"word": word}), headers=H))
        file = f"/data/.starsheets/people/{u}.words.json"

        if case == "order":
            with s.setup():
                put("keptword")
                s.open("sheets")
                s.click_xy(71, 44)
                time.sleep(0.5)
                s.click_text("Settings"); s.click_text("settings:section:spelling"); D.open_window(s)
                assert s.wait_for(lambda: spell("source") == "Server" and spell("words") == ["keptword"], 20), s.snapshot("spell")
                held, done = [], []
                # Card 634: every change is a POST to /api/words/change.
                pg.route(re.compile(r"/api/words(/change)?$"), lambda x: held.append(x) if x.request.method == "POST" and not held else x.continue_())
                pg.on("response", lambda r: done.append((r.request.method, r.status)) if "/api/words" in r.url else None)
                D.add(s, w)
                assert s.wait_for(lambda: held and w in spell("words"), 15), "the adding is on its way"
            D.remove(s, w)
            time.sleep(2)
            held[0].continue_()
            both = s.wait_for(lambda: sum(m != "GET" for m, _ in done) >= 2, 20)
            s.need(both, "both changes were answered", done)
            time.sleep(1.5)
            rec("the removed word is gone on the server", on_server() == ["keptword"], (on_server(), done))
            rec("and on the page", spell("words") == ["keptword"], spell("words"))
            return

        if case in ("import", "persons", "account"):
            def settings():
                s.open("sheets")
                s.click_xy(71, 44)
                time.sleep(0.5)
                s.click_text("Settings"); s.click_text("settings:section:spelling"); D.open_window(s)
                assert s.wait_for(lambda: spell("source") == "Server", 20), s.snapshot("spell")

            def add(word):
                D.add(s, word)

        if case == "import":
            with s.setup():
                put("keptword")
                put("import")
                settings()
            D.remove(s, "import")
            rec("the word is gone on the server", s.wait_for(lambda: on_server() == ["keptword"], 10), on_server())
            add(w)
            rec("a word after it goes up", s.wait_for(lambda: w in on_server(), 10), on_server())
            return

        if case == "persons":
            NAMELESS = "fromlongago"
            nameless = lambda: pg.evaluate("localStorage.getItem('starsheets_words')")
            with s.setup():
                s.open("sheets")
                pg.evaluate("w => localStorage.setItem('starsheets_words', w)", NAMELESS)
                settings()
            # Signed out elsewhere: Sheets shows its sign-in page about a second later, so the word is typed already.
            D.add(s, w, lambda: rq.post(s.base + "/api/logout", data="{}", headers=H))
            time.sleep(3)
            s.shot(f"{BR}-persons-first")
            with s.setup():
                s.sign_in(*other)
                settings()
                time.sleep(4)
            rec("the other account's list is as it was", on_server() == [], on_server())
            rec("and so is its page", spell("words") == [], spell("words"))
            with s.setup():
                s.sign_in(u, p)
                settings()
            rec("back with the first one the word goes up", s.wait_for(lambda: on_server() == [w], 15), on_server())
            time.sleep(1)
            rec("and it no longer waits in the browser", not pg.evaluate("w => Object.values(localStorage).some(v => v.includes(w))", w))
            rec("the list without a name stays where it is", nameless() == NAMELESS, nameless())
            return

        if case == "account":
            waiting = lambda: pg.evaluate("w => Object.entries(localStorage).filter(([k, v]) => v.includes(w))", w)
            with s.setup():
                settings()
            # Signed out elsewhere: Sheets shows its sign-in page about a second later, so the word is typed already.
            D.add(s, w, lambda: rq.post(s.base + "/api/logout", data="{}", headers=H))
            s.need(s.wait_for(waiting, 10), "the word waits in the browser", s.snapshot("spell"))
            before = waiting()
            with s.setup():
                r = admin.request.delete(s.base + f"/api/users?username={u}", headers=H)
                assert r.status == 200, (r.status, r.text()[:200])
                js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
                admin.close()
                s.sign_in(u, p)
                settings()
                time.sleep(4)
            rec("a new account starts with an empty dictionary", on_server() == [], on_server())
            rec("and so is its page", spell("words") == [], spell("words"))
            s.shot(f"{BR}-account")
            add("hersword")
            rec("a word of its own goes up, alone", s.wait_for(lambda: on_server() == ["hersword"], 10), on_server())
            rec("what waits for another account stays as it is", waiting() == before, (before, waiting()))
            return

        if case == "docsfull":
            with s.setup():
                put("keptword")
                s.open("docs")
                s.click_text("menu:File")
                time.sleep(0.5)
                s.click_text("Settings"); s.click_text("settings:section:spelling"); D.open_window(s)
                assert s.wait_for(lambda: spell("userWords") == ["keptword"], 30), s.snapshot("spell")
                full = json.dumps({"words": sorted("w" + str(100000 + i) for i in range(5000))}).encode()
                inside(f"cat > {file}", full)
            D.add(s, w)
            rec("the window says that the dictionary is full", s.wait_for(lambda: "full" in json.dumps(spell("myDictionary") or {}), 10), spell("myDictionary"))
            s.shot(f"{BR}-docsfull")
            return

        if case in ("lost", "lostdocs"):
            app = "docs" if case == "lostdocs" else "sheets"
            here = lambda: spell("userWords" if app == "docs" else "words") or []
            closing_asks = lambda: pg.evaluate("!window.dispatchEvent(new Event('beforeunload', {cancelable: true}))")
            with s.setup():
                put("keptword")
                s.open(app)
                if app == "docs":
                    s.click_text("menu:File")
                else:
                    s.click_xy(71, 44)
                time.sleep(0.5)
                s.click_text("Settings"); s.click_text("settings:section:spelling"); D.open_window(s)
                assert s.wait_for(lambda: here() == ["keptword"], 30), s.snapshot("spell")
                gone, again = [], []
                def lose(x):
                    if gone and again is not None and x.request.method == "GET":
                        return again.append(x)  # the page reads the list again at once, and with it the note goes
                    if (x.request.post_data_json or {}).get("remove") and not gone:
                        x.fetch()
                        return gone.append(x)
                    x.continue_()
                pg.route(re.compile("/api/words"), lose)
            D.remove(s, "keptword")
            s.need(s.wait_for(lambda: gone and on_server() == [], 15), "the server took the word out, the page never heard", on_server())
            time.sleep(0.5)
            # As a person does it: aimed before the note that no answer came, clicked after it. It must not move Undo.
            at = (s.snapshot("targets") or {}).get("dict:undo")
            s.need(at, "Undo is offered", s.snapshot("targets"))
            gone[0].abort()
            s.need(s.wait_for(lambda: spell("failed") if app == "docs" else spell("error"), 10), "the page knows that no answer came", s.snapshot("spell"))
            s.shot(f"{BR}-{case}-no-answer")
            reads, again = again, None
            for x in reads:
                x.continue_()
            s.click_xy(*at)
            rec("Undo shows the word again at once", s.wait_for(lambda: here() == ["keptword"], 5), here())
            rec("Undo puts the word back on the server", s.wait_for(lambda: on_server() == ["keptword"], 25), on_server())
            time.sleep(1.5)
            rec("and it stays on the page", here() == ["keptword"], here())
            rec("closing the page asks nothing now", not closing_asks())
            with s.setup():
                pg.unroute(re.compile("/api/words"))
                s.ctx.set_offline(True)
            D.add(s, w)
            time.sleep(5)
            s.shot(f"{BR}-{case}-offline")
            rec("without a connection the word stays on the page", w in here(), here())
            # Card 634: it waits in this browser, so closing the page loses nothing and need not ask.
            waits = pg.evaluate("Object.entries(localStorage).filter(e => e[0].startsWith('starbase.words.')).map(e => e[1]).join()")
            rec("it waits in this browser, so closing the page asks nothing", w in waits and not closing_asks(), waits)
            s.ctx.set_offline(False)
            rec("the connection is back: it goes up by itself", s.wait_for(lambda: w in on_server(), 12), on_server())
            return

        w = "wrld"  # short, so the click below lands on it
        with s.setup():
            put("keptword"); put("secondword")
            whole = inside(f"cat {file}")
            broken = whole[:-6]
            inside(f"cat > {file}", broken)
        if case == "docs":
            with s.setup():
                s.open("docs")
                assert s.wait_for(lambda: spell("load") not in (None, "pending"), 40), s.snapshot("spell")
            rec("the list could not be read, it is not empty", spell("load") == "offline", s.snapshot("spell"))
            time.sleep(2)
            rec("the file keeps every byte", inside(f"cat {file}") == broken, inside(f"cat {file}"))
            return
        with s.setup():
            s.open("sheets")
            s.click_xy(*CELL)
            pg.keyboard.type(w, delay=60)
            assert s.wait_for(lambda: spell("marked") == [w], 30), s.snapshot("spell")
            s.click_xy(CELL[0] - 20, CELL[1])  # on the word itself
            time.sleep(0.5)
            s.shot(f"{BR}-{case}-menu")
        s.click_text("spell:word:add")
        said = s.wait_for(lambda: "is damaged" in json.dumps(s.snapshot("account") or {}), 10)
        rec("the page says why it didn't work", said, s.snapshot("account"))
        s.shot(f"{BR}-{case}-said")
        time.sleep(1.5)
        rec("the file keeps every byte", inside(f"cat {file}") == broken, inside(f"cat {file}"))
        with s.setup():
            inside(f"cat > {file}", whole)
            s.open("sheets")
            s.click_xy(*CELL)
            pg.keyboard.type("hello", delay=60)
        rec("mended: the old words are there and the new one joins them", s.wait_for(lambda: on_server() == sorted(["keptword", "secondword", w]), 25), on_server())


def notebook(s, rec, js, other, w):
    pg, rq = s.pg, s.ctx.request
    notes = lambda: dig(s.snapshot(), "home", "notes") or {}
    t = "2026-12-24T06:00:00Z"
    with s.setup():
        nb = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": "Shared"}), headers=H))["id"]
        url = f"{s.base}/api/notes/{nb}"
        tag = lambda r: {**H, "If-Match": r.headers["etag"].strip('"')}
        r = rq.get(url)
        js(rq.put(url, data=json.dumps({**r.json(), "notes": [{"id": "n1", "title": "One", "text": "start", "state": "active", "created": t, "modified": t}]}), headers=tag(r)))
        js(rq.put(url + "/share", data=json.dumps({"people": {other[0]: "edit"}}), headers=H))
        s.open("drive", path=f"/?test=&notes={nb}")
        assert s.wait_for(lambda: notes().get("id") == nb and notes().get("open"), 30), "the notebook shows"
        s.click_text("notes:card:0")
        s.need_text("notes:note-text")
        s.click_text("notes:note-text")
        pg.keyboard.press("Control+End")
        pg.keyboard.type(" " + w, delay=50)
        # The second person saves meanwhile.
        c2 = s.b.new_context()
        js(c2.request.post(s.base + "/api/login", data=json.dumps({"username": other[0], "password": other[1]}), headers=H))
        r = c2.request.get(url)
        book = r.json()
        book["notes"][0]["text"] = "written by the other person"
        js(c2.request.put(url, data=json.dumps(book), headers=tag(r)))
    s.click_text("notes:note-done")
    # Card 700: both are kept, one of them in a copy beside the note.
    kept = lambda all: any(n["text"] == "written by the other person" for n in all) and any(w in n["text"] for n in all)
    rec("both texts are on the server", s.wait_for(lambda: kept(js(rq.get(url))["notes"]), 20), (js(rq.get(url)), notes()))
    rec("both are on the page, without an error", s.wait_for(lambda: kept(notes().get("notes") or []) and not notes().get("error"), 20), notes())
    s.shot(f"{BR}-notebook")
    c2.close()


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
