#!/usr/bin/env python3
"""Card 545: the browser's Back button while a note is open. What was typed is saved first, as Done does; if it can't
be saved the person is asked, and the text is still there.

In SBK_BROWSER (chromium or firefox), each case with a new person and two notebooks of their own:
 done     control: type, Done: the words are in the notebook on the server.
 in       notebook Alpha, then Beta, type in Beta's note, Back: the words are on the server and Alpha shows.
 out      Drive, Notes, type in the note, Back until Notes is left: the words are on the server and Drive shows.
 forward  as out, and Forward straight after Back: the notebook shows. Both presses can come before the page draws once:
          then the note was never left and is still open; Done must put the words on the server.
 draft    words in the Take-a-note box, Back: a note with them is on the server.
 refused  the save does not get through, Back: asked. "Keep editing": the address names the notebook again and the
          words are on the page; once the server answers, "Try again" puts them there.
 click    as out, but the save is slow and while Back waits the person clicks Alpha: the address names Notes again at
          once, nothing opens under it, the words are saved and Alpha shows.
"The words are on the server" = in the note that was open (draft: in one new note), and no other note was made.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, secrets, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ARGS = [x for i, x in enumerate(sys.argv[1:], 1) if not x.startswith("--") and not (sys.argv[i - 1].startswith("--") and "=" not in sys.argv[i - 1])]
CASES = (ARGS[0] if ARGS else "done,in,out,forward,draft,refused,click").split(",")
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

        notes = lambda: dig(s.snapshot(), "home", "notes")
        w = "qq" + secrets.token_hex(4)
        with s.setup():
            oc = s.b.new_context()
            js(oc.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            js(oc.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
            oc.close()
            s.sign_in(u, p)
            make = lambda n: js(rq.post(s.base + "/api/notes", data=json.dumps({"name": n}), headers=H))["id"]
            A, B = make("Alpha"), make("Beta")
            r = rq.get(f"{s.base}/api/notes/{B}")
            t = "2026-12-24T06:00:00Z"
            body = {**r.json(), "notes": [{"id": "n1", "title": "One", "text": "start one", "state": "active", "created": t, "modified": t}]}
            js(rq.put(f"{s.base}/api/notes/{B}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))

            def stored():
                """0: the words are nowhere; 1: where they belong and nothing else changed; else what is there."""
                got = [(n["id"], n["state"], n["text"]) for n in js(rq.get(f"{s.base}/api/notes/{B}"))["notes"]]
                if w not in json.dumps(got):
                    return 0
                if case == "draft":
                    new = [n[1:] for n in got if n[0] != "n1"]
                    return 1 if new == [("active", w)] and ("n1", "active", "start one") in got else got
                return 1 if got == [("n1", "active", "start one " + w)] else got

            if case in ("out", "forward", "click"):
                s.open("drive")
                s.need_text("bar:logo")
                first = pg.evaluate("history.length")
                s.click_text("bar:logo")
                s.click_text("Notes")
                assert s.wait_for(lambda: dig(notes(), "open"), 30), "Notes shows"
                if dig(notes(), "id") != B:
                    s.click_text("Beta")
            else:
                s.open("drive", path=f"/?test=&notes={A}")
                assert s.wait_for(lambda: dig(notes(), "id") == A and dig(notes(), "open"), 30), "Alpha shows"
                s.click_text("Beta")
            assert s.wait_for(lambda: dig(notes(), "id") == B and dig(notes(), "open") and f"notes={B}" in pg.url, 30), pg.url
            if case == "draft":
                s.click_text("notes:new-text")
                pg.keyboard.type(w, delay=50)
                assert s.wait_for(lambda: dig(notes(), "draftChars") == len(w), 15), "typed in the box"
            else:
                s.click_text("notes:card:0")
                s.need_text("notes:note-text")
                s.click_text("notes:note-text")
                pg.keyboard.press("Control+End")
                pg.keyboard.type(" " + w, delay=50)
                time.sleep(1.5)
                assert dig(notes(), "noteDialog") == "n1", "the note is open"
            assert stored() == 0, "not on the server yet"
            s.shot(f"{BR}-{case}-typed")
            held, slow = [], [True]
            if case == "click":
                pg.route("**/api/notes/*", lambda x: held.append(x) if slow and x.request.method == "PUT" else x.continue_())
            if case == "refused":
                pg.route("**/api/notes/*", lambda x: x.abort() if x.request.method == "PUT" else x.continue_())
        if case == "done":
            s.click_text("notes:note-done")
            rec("the words are on the server", s.wait_for(lambda: stored() == 1, 25), stored())
            return
        if case == "click":
            with s.setup():
                pg.evaluate("n => history.go(-n)", pg.evaluate("history.length") - first)
                assert s.wait_for(lambda: held and "notes" not in pg.url and not dig(notes(), "noteDialog"), 25), (pg.url, len(held))
                assert stored() == 0, "the save is still on its way"
            s.click_text("Alpha")
            rec("the address names Notes again", s.wait_for(lambda: f"notes={B}" in pg.url and "app=notes" in pg.url, 10), pg.url.split("?")[-1])
            slow.clear()
            for x in held:
                x.continue_()
            rec("the words are on the server, in that note", s.wait_for(lambda: stored() == 1, 25), stored())
            rec("Alpha shows, in Notes", s.wait_for(lambda: dig(notes(), "id") == A and dig(notes(), "open") and f"notes={A}" in pg.url and "app=notes" in pg.url, 30), pg.url.split("?")[-1])
            s.shot(f"{BR}-{case}")
            return
        pg.go_back(wait_until="commit")
        if case == "refused":
            rec("asked", s.wait_for(lambda: "notes:stay" in (s.snapshot("targets") or {}), 25), notes())
            s.shot(f"{BR}-{case}-asked")
            if not res[-1]:
                return
            s.click_text("notes:stay")
            rec("the address names the notebook again", s.wait_for(lambda: f"notes={B}" in pg.url and "app=notes" in pg.url, 15), pg.url.split("?")[-1])
            rec("the words are on the page, not on the server", json.dumps(dig(notes(), "notes")).count(w) == 1 and stored() == 0, notes())
            pg.unroute("**/api/notes/*")
            s.click_text("notes:retry")
            rec("Try again puts them on the server", s.wait_for(lambda: stored() == 1, 25), stored())
            return
        if case == "forward":
            pg.go_forward(wait_until="commit")
            time.sleep(3)
            if dig(notes(), "noteDialog"):
                print(f"[{BR}] forward: the note is still open, Done", flush=True)
                s.click_text("notes:note-done")
        rec("the words are on the server, once", s.wait_for(lambda: stored() == 1, 25), stored())
        if case == "forward":
            rec("the notebook shows", s.wait_for(lambda: dig(notes(), "id") == B and dig(notes(), "open") and f"notes={B}" in pg.url, 30), pg.url.split("?")[-1])
            rec("with the words", s.wait_for(lambda: json.dumps(dig(notes(), "notes")).count(w) == 1, 15), notes())
        elif case == "out":
            for _ in range(3):
                if "notes" not in pg.url:
                    break
                time.sleep(3)
                pg.go_back(wait_until="commit")
            rec("Drive shows", s.wait_for(lambda: not notes() and "notes" not in pg.url, 30), pg.url.split("?")[-1])
        else:
            rec("Alpha shows", s.wait_for(lambda: dig(notes(), "id") == A and dig(notes(), "open") and f"notes={A}" in pg.url, 30), pg.url.split("?")[-1])
        time.sleep(3)
        rec("still there, once", stored() == 1, stored())
        s.shot(f"{BR}-{case}")


for c in CASES:
    run(c)
    Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
