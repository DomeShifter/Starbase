#!/usr/bin/env python3
"""Card 700: two pages on one notebook. Whatever each of them wrote is there afterwards, and nobody has to reload.

Real mouse and keyboard, in SBK_BROWSER (chromium or firefox), each case with new people of its own:
 both     two pages. One writes in a note, then in a second one that stays open (saved at a pause). The other page, which is
          behind, writes in that second note too: everything is saved, one text in the note, the other in a copy beside it.
 shown    a note is open and being typed in while the other page changes another note and adds one. The tab is shown
          again: the change is there, the words and the open note stay, and Done saves them. (Every page of a scripted
          browser counts as visible, so the event is sent by the script.)
 cursor   the cursor is in the middle of an open note, nothing typed. The other page adds words to it, the tab is shown
          again: what is typed next, without a click, is at that place.
 forever  somebody else writes in a note while the owner's page is behind; the owner deletes it, then "Delete forever".
          Words the owner never saw don't go: the note stays in the Bin and shows them.
 book     one page. Words are in the "Take a note" box, not added; "Delete notebook" is clicked while the save is slow: the
          notebook goes only once they are saved, and Undo brings it back with them.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = ("both", "shown", "cursor", "forever", "book")
CASES = next((a.split(",") for a in sys.argv[1:] if set(a.split(",")) <= set(ALL)), ALL)
BR = os.environ.get("SBK_BROWSER") or "chromium"
T = "2026-12-24T06:00:00.000Z"
res = []


def js(r):
    assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
    return r.json()


def note(nid, title, text, **more):
    return {"id": nid, "title": title, "text": text, "state": "active", "created": T, "modified": T, **more}


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        rq = s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:500], flush=True)

        nt = lambda: dig(s.snapshot(), "home", "notes") or {}
        targets = lambda: s.snapshot().get("targets") or {}
        idle = lambda: nt().get("open") and not any(nt().get(k) for k in ("dirty", "pending", "error", "waiting", "itemOps"))

        def person(name):
            u, p = name + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            admin = s.b.new_context()
            js(admin.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": name.title(), "password": p}), headers=H))
            admin.close()
            return u, p

        def notebook(name, notes, labels=()):
            nb = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": name}), headers=H))["id"]
            r = rq.get(f"{s.base}/api/notes/{nb}")
            body = {**r.json(), "notes": notes, "labels": list(labels)}
            js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            return nb

        stored = lambda nb: js(rq.get(f"{s.base}/api/notes/{nb}"))
        of = lambda nb, nid: next((n for n in stored(nb)["notes"] if n["id"] == nid), None)

        def show(nb):
            s.open("drive", path=f"/?test=&notes={nb}")
            assert s.wait_for(lambda: nt().get("id") == nb and idle(), 40), f"the notebook shows: {nt()}"

        def second_page():
            """Another page of the same person, in front; answers the first one."""
            first, s.pg = s.pg, s.ctx.new_page()
            return first

        def shows(target, secs=15):
            return bool(s.wait_for(lambda: target in targets(), secs))

        def to_bin(nid):
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index(nid)}")
            assert s.wait_for(lambda: nt().get("noteDialog") == nid, 10), nt()
            s.click_text("notes:note-delete")

        def write(text):
            s.click_text("notes:new-text")
            s.pg.keyboard.type(text, delay=30)
            s.click_text("notes:add")

        with s.setup():
            me = person("nia")
            s.sign_in(*me)

        def type_in(nid, words, done=True):
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index(nid)}")
            assert s.wait_for(lambda: nt().get("noteDialog") == nid, 10), nt()
            s.click_text("notes:note-text")
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.type(words, delay=30)
            if done:
                s.pg.wait_for_timeout(300)
                s.click_text("notes:note-done")

        texts = lambda: sorted(n["text"] for n in stored(nb)["notes"] if n["state"] == "active")

        if case == "book":
            with s.setup():
                nb = notebook("Gone", [note("n1", "Eggs", "six")])
                show(nb)
            held, slow = [], [True]
            s.pg.route(f"**/api/notes/{nb}", lambda x: held.append(x) if slow and x.request.method == "PUT" else x.continue_())
            s.click_text("notes:new-text")
            s.pg.keyboard.type("buy milk", delay=30)
            s.click_text("notes:notebook-menu")
            s.click_text("Delete notebook")
            assert s.wait_for(lambda: held, 10), nt()
            s.pg.wait_for_timeout(1000)
            rec("not deleted before the words are saved", rq.get(f"{s.base}/api/notes/{nb}").status == 200 and nt().get("open"), nt())
            rec("nothing can be typed meanwhile", not {"notes:new-text", "notes:card:0"} & set(targets()), sorted(targets()))
            s.shot(f"{BR}-book")
            slow.clear()
            for x in held:
                x.continue_()
            rec("then it goes", s.wait_for(lambda: nt().get("bookUndo") and rq.get(f"{s.base}/api/notes/{nb}").status == 404, 20), nt())
            s.click_text("Undo")
            rec("and comes back with the words", s.wait_for(lambda: idle() and sorted(n["text"] for n in stored(nt()["id"])["notes"]) == ["buy milk", "six"], 20), nt())
            return

        if case == "both":
            with s.setup():
                nb = notebook("Both", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
                show(nb)
                first = second_page()
                show(nb)
                type_in("n1", " brown")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["text"] == "six brown", 15), stored(nb)
                # Open here before the other page writes in it: opening it asks for the newest.
                type_in("n2", " cream", done=False)
                second, s.pg = s.pg, first
                # This page asks too when it opens the note, and the other's words are saved after 1.5 seconds: without an
                # answer it is behind, however fast either of them is.
                first.route("**/api/notes/*since=*", lambda x: x.abort())
                first.bring_to_front()
            type_in("n2", " barista")
            both = ["oat barista", "oat cream", "six brown"]
            rec("everything is saved: two texts in one note, one there, one in a copy", s.wait_for(lambda: texts() == both, 20), (stored(nb), nt()))
            rec("the page shows all and no error", s.wait_for(lambda: idle() and sorted(n["text"] for n in nt()["notes"]) == both, 10), nt())
            s.pg = second
            second.bring_to_front()
            s.click_text("notes:note-done")
            s.pg.wait_for_timeout(2500)
            rec("Done on the other page makes no second copy", texts() == both, (stored(nb), nt()))
            s.shot(f"{BR}-both")
            rec("the copy is named after the note", "Milk (copy)" in [n["title"] for n in stored(nb)["notes"]], stored(nb))
            rec("and nothing is unsaved", s.wait_for(idle, 10), nt())
            return

        if case == "shown":
            with s.setup():
                nb = notebook("Shown", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
                show(nb)
                type_in("n1", " and more", done=False)
                first = second_page()
                show(nb)
                type_in("n2", " barista")
                assert s.wait_for(lambda: idle() and of(nb, "n2")["text"] == "oat barista", 15), stored(nb)
                write("a new one")
                assert s.wait_for(lambda: idle() and "a new one" in texts(), 15), stored(nb)
                s.pg = first
                first.bring_to_front()
            s.pg.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
            rec("what changed is there", s.wait_for(lambda: {"oat barista", "a new one"} <= {n["text"] for n in nt()["notes"]}, 20), nt())
            rec("the note is still open", nt().get("noteDialog") == "n1", nt())
            s.pg.keyboard.type(" words", delay=30)
            s.pg.wait_for_timeout(300)
            s.shot(f"{BR}-shown")
            s.click_text("notes:note-done")
            rec("Done saves what was typed before and after", s.wait_for(lambda: texts() == ["a new one", "oat barista", "six and more words"], 20), (stored(nb), nt()))
            rec("no copy, no error", s.wait_for(idle, 10) and len(stored(nb)["notes"]) == 3, nt())
            return

        if case == "cursor":
            with s.setup():
                nb = notebook("Cursor", [note("n1", "Eggs", "one two")])
                show(nb)
                type_in("n1", "", done=False)
                for key in ("Control+Home", "ArrowRight", "ArrowRight", "ArrowRight"):
                    s.pg.keyboard.press(key)
                s.pg.wait_for_timeout(300)
                first = second_page()
                show(nb)
                type_in("n1", " three")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["text"] == "one two three", 15), stored(nb)
                s.pg = first
                first.bring_to_front()
            s.pg.evaluate("document.dispatchEvent(new Event('visibilitychange'))")
            rec("their words are there", s.wait_for(lambda: [n["text"] for n in nt()["notes"]] == ["one two three"], 20), nt())
            s.pg.keyboard.type("XY", delay=30)
            s.pg.wait_for_timeout(300)
            s.shot(f"{BR}-cursor")
            s.click_text("notes:note-done")
            rec("typed on at the same place without a click", s.wait_for(lambda: texts() == ["oneXY two three"], 15), stored(nb))
            return

        if case == "forever":
            with s.setup():
                nb = notebook("Forever", [note("n1", "Eggs", "six")])
                show(nb)
                first = second_page()
                show(nb)
                type_in("n1", " by a colleague")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["text"] == "six by a colleague", 15), stored(nb)
                s.pg.close()
                s.pg = first
                # Opening the note asks for the newest: that gets no answer here, so the page stays behind.
                s.pg.route("**/api/notes/*since=*", lambda x: x.abort())
                # The delete's answer is slow, so that "Delete forever" is asked for before it.
                held = []
                s.pg.route("**/items/n1/bin*", lambda x: held.append(x))
            to_bin("n1")
            s.click_text("notes:nav:bin")
            s.click_text("notes:card:0:forever")
            s.click_text("notes:confirm:ok")
            assert s.wait_for(lambda: held, 10), nt()
            for x in held:
                x.continue_()
            s.pg.unroute("**/items/n1/bin*")
            s.wait_for(lambda: not nt().get("itemOps"), 15)
            s.pg.wait_for_timeout(1500)
            rec("the colleague's words are still in the Bin", (of(nb, "n1") or {}).get("text") == "six by a colleague", stored(nb))
            rec("and the page shows them", s.wait_for(lambda: [n["text"] for n in nt()["notes"]] == ["six by a colleague"], 10), nt())
            s.shot(f"{BR}-forever")
            if of(nb, "n1"):
                s.click_text("notes:card:0:forever")
                s.click_text("notes:confirm:ok")
                rec("asked again, it goes", s.wait_for(lambda: of(nb, "n1") is None, 15), stored(nb))


broken = None
for c in CASES:
    try:
        run(c)
    except Exception as e:  # the other cases still run; the first fault ends the script
        print(f"STOPPED [{BR}] {c}: {type(e).__name__}: {str(e)[:400]}", flush=True)
        broken = broken or e
    Session._open = False
if broken:
    raise broken
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
