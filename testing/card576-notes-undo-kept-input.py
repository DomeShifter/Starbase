#!/usr/bin/env python3
"""Card 576: a note brought back with Undo never goes with its text, and a stuck delete says so.

In SBK_BROWSER (chromium or firefox), each case with a new person and a notebook of their own (one note, n1):
 undone  no network: a new note, Delete, Undo, type more, Done. Network back, ONE "Try again": the server never had the
         note, so it answers the delete "gone"; the note must be on the server, with all its text.
 gone    n1 deleted, its Undo doesn't get through, typed in; meanwhile n1 is deleted for good. "Try again": the text
         must still be on the page and be saved as a note (card 700; before, it stayed unsaved).
 held    a delete doesn't get through, then a rename does: "Try again" must still be there after typing in another
         note, and both are sent.
Since card 419 the page also tries again by itself: with the network back it may be faster than the click.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, secrets, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "undone,gone,held").split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
res = []


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        pg, rq = s.pg, s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:400], flush=True)

        def js(r):
            assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
            return r.json()

        notes = lambda: dig(s.snapshot(), "home", "notes") or {}
        targets = lambda: s.snapshot("targets") or {}
        w = "qq" + secrets.token_hex(4)

        def card(nid):
            """The place of note `nid` on the wall now."""
            assert s.wait_for(lambda: nid in [n["id"] for n in notes().get("notes") or []], 15), (nid, notes())
            return [n["id"] for n in notes()["notes"]].index(nid)

        def open_note(nid):
            s.click_text(f"notes:card:{card(nid)}")
            assert s.wait_for(lambda: notes().get("noteDialog") == nid, 15), "the note is open"

        def type_more(nid, words):
            open_note(nid)
            s.click_text("notes:note-text")
            pg.keyboard.press("Control+End")
            pg.keyboard.type(words, delay=50)
            time.sleep(1)
            s.click_text("notes:note-done")
            assert s.wait_for(lambda: not notes().get("noteDialog"), 10), "closed"

        def delete(nid, after_save=False):
            """`after_save`: the note's words are not saved yet, so its delete waits for them (card 419)."""
            open_note(nid)
            s.click_text("notes:note-delete")
            stuck = lambda n: f"bin:{nid}" in (n.get("itemOps") or []) and n.get("waiting") if after_save else n.get("opHeld")
            assert s.wait_for(lambda: stuck(notes()), 20), ("the delete is held", notes())

        def network_back(what):
            """Whether "Try again" was there until then."""
            shown = s.wait_for(lambda: "notes:retry" in targets(), 10)
            pg.unroute(what)
            return shown

        with s.setup():
            oc = s.b.new_context()
            js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            js(oc.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
            oc.close()
            s.sign_in(u, p)
            B = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": "Beta"}), headers=H))["id"]
            r = rq.get(f"{s.base}/api/notes/{B}")
            t = "2026-12-24T06:00:00Z"
            mk = lambda i, x: {"id": i, "title": i, "text": x, "state": "active", "created": t, "modified": t}
            body = {**r.json(), "notes": [mk("n1", "start one"), mk("n2", "start two")]}
            js(rq.put(f"{s.base}/api/notes/{B}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            stored = lambda: {n["id"]: (n["state"], n["text"]) for n in js(rq.get(f"{s.base}/api/notes/{B}"))["notes"]}
            start = {"n1": ("active", "start one"), "n2": ("active", "start two")}
            s.open("drive", path=f"/?test=&notes={B}")
            assert s.wait_for(lambda: notes().get("id") == B and notes().get("open"), 30), "the notebook shows"

            if case == "undone":
                pg.route("**/api/notes/**", lambda x: x.abort())
                s.click_text("notes:new-text")
                pg.keyboard.type(w, delay=50)
                assert s.wait_for(lambda: notes().get("draftChars") == len(w), 15), "typed in the box"
                s.click_text("notes:add")
                assert s.wait_for(lambda: notes().get("waiting"), 20), "the save got no answer"
                nid = next(n["id"] for n in notes()["notes"] if n["text"] == w)
                delete(nid, after_save=True)
                s.click_text("message:undo")
                card(nid)
                type_more(nid, " more")
                assert stored() == start, "nothing on the server"
                there = network_back("**/api/notes/**")
            elif case == "gone":
                pg.route("**/items/n1/restore*", lambda x: x.abort())
                open_note("n1")
                s.click_text("notes:note-delete")
                assert s.wait_for(lambda: stored()["n1"][0] == "binned", 20), "deleted on the server"
                s.click_text("message:undo")
                assert s.wait_for(lambda: notes().get("opHeld"), 20), "the Undo is held"
                type_more("n1", " " + w)
                assert w in json.dumps(notes()["notes"]), "typed after the Undo"
                js(rq.post(f"{s.base}/api/notes/{B}/items/n1/forget"))
                there = network_back("**/items/n1/restore*")
            else:
                pg.route("**/items/n1/bin", lambda x: x.abort())
                delete("n1")
                s.click_text("notes:notebook-menu")
                s.click_text("Rename")
                s.click_text("notes:rename-name")
                pg.keyboard.press("Control+a")
                pg.keyboard.type("Gamma", delay=50)
                s.click_text("notes:rename-go")
                assert s.wait_for(lambda: str(notes().get("name")).startswith("Gamma") and not notes().get("error"), 20), "renamed"
                type_more("n2", " " + w)
                time.sleep(2)
                assert stored() == start, "nothing on the server"
                there = network_back("**/items/n1/bin")
            s.shot(f"{BR}-{case}-before")

        rec("Try again is there", there, notes())
        if not there:
            return
        if at := targets().get("notes:retry"):
            pg.mouse.click(at[0], at[1])
        if case == "undone":
            want = {**start, nid: ("active", w + " more")}
            rec("the note is on the server with all its text", s.wait_for(lambda: stored() == want, 25), (stored(), notes().get("error")))
        elif case == "gone":
            there = lambda all: ["start one " + w] == [x for x in all if w in x]
            rec("the text is on the page", s.wait_for(lambda: not notes().get("itemOps") and there([x["text"] for x in notes()["notes"]]), 25), notes())
            rec("and on the server, once", s.wait_for(lambda: there([x[1] for x in stored().values()]), 25), (stored(), notes()))
        else:
            want = {"n1": ("binned", "start one"), "n2": ("active", "start two " + w)}
            rec("the delete and the text are on the server", s.wait_for(lambda: stored() == want, 25), (stored(), notes()))
        rec("nothing waits any more", s.wait_for(lambda: "notes:retry" not in targets() and not notes().get("dirty"), 15), notes())
        s.shot(f"{BR}-{case}-after")


for c in CASES:
    run(c)
    Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
