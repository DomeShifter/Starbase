#!/usr/bin/env python3
"""Card 634, delivery 1: the person's own words are kept as typed, in one book everywhere.

In SBK_BROWSER (chromium or firefox), each case with a new person of its own:
 sheets   Settings > Spelling: a word with capitals is kept that way, removed, and back as it was with Undo; the word
          "import" can be removed.
 docs     the same window in Docs: capitals, remove, Undo.
 reload   Sheets, the dictionary can't be read: a word added from the cell menu waits, the page is reloaded, and once
          the file is mended the word is on the account with its capitals.
 account  another person signs in in the same browser: a word added on the page still open never lands in their list.
 lost     Sheets: the server removes a word but its answer never comes; Undo must put it back on the server as it was.
          Then without a connection a word is added: closing asks nothing, the word waits in the browser, and goes up by
          itself when the connection is back.
 damaged  Docs, the file is damaged: "Start a new dictionary" is there; the damaged file is kept aside byte for byte, and
          the list can be added to again.
 slides   Slides: a dictionary that can't be read is said to be so, never empty; mended, the words are there.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, subprocess, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "sheets,docs,reload,account,lost,damaged,slides").split(",")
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
            other = person(oc, "Oma") if case == "account" else None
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

        if case == "lost":
            kept = lambda: ((words().get("more") or {}).get("kept") or {})
            asks = lambda: pg.evaluate("!window.dispatchEvent(new Event('beforeunload', {cancelable: true}))")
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
            rec("nothing lands in the other person's dictionary", words()["words"] == [], words())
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
