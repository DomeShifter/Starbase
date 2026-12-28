#!/usr/bin/env python3
"""Card 700: in Notes a refusal stops no save, "Delete forever" reaches only the delete it is about, a label on notes is not
deleted in one click, and nothing typed after Create lands in the notebook that is being left.

Real mouse and keyboard, in SBK_BROWSER (chromium or firefox), each case with new people of its own:
 later    two pages on one notebook. One restores a note and deletes it again; "Delete forever" on the other page is about
          the first delete, so the note stays in the Bin, on the server and on that page.
 refused  two pages. One deletes a notebook for good that the other still shows in the Notes Bin; Restore there is refused,
          and what is typed after it is still saved.
 label    a label on two notes: the bin button asks; Cancel keeps it, "Delete label" takes it off and keeps the notes.
 editor   somebody who may edit a shared notebook finds no "Delete forever" and no "Empty bin"; its owner does.
 made     words are in the box and a new notebook is made; the list is slow. The old notebook can't be typed in meanwhile,
          the words are in the old one on the server and not in the new one.
Args: [CASES comma].  Run by starbase-browser-kit."""
import json, os, re, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
CASES = (next((a for a in sys.argv[1:] if not a.startswith("-") and "," in a or a in ("later", "refused", "label", "editor", "made")), "")
         or "later,refused,label,editor,made").split(",")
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

        if case == "later":
            with s.setup():
                nb = notebook("Later", [note("n1", "Eggs", "six"), note("n2", "Milk", "oat")])
                show(nb)
                to_bin("n1")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["state"] == "binned"), stored(nb)
                before = of(nb, "n1")["binned"]
                s.click_text("notes:nav:bin")
                assert shows("notes:card:0:forever"), nt()
                first = second_page()
                show(nb)
                s.click_text("notes:nav:bin")
                s.click_text("notes:card:0:restore")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["state"] == "active"), stored(nb)
                s.pg.wait_for_timeout(1300)  # another second, so that the two deletes have different times
                s.click_text("notes:nav:notes")
                to_bin("n1")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["state"] == "binned"), stored(nb)
                assert of(nb, "n1")["binned"] != before, "a delete of its own"
                other, s.pg = s.pg, first
            s.click_text("notes:card:0:forever")
            assert shows("notes:confirm:ok")
            s.shot(f"{BR}-forever")
            s.click_text("notes:confirm:ok")
            s.wait_for(lambda: not nt().get("itemOps"), 15)
            s.pg.wait_for_timeout(1000)
            rec("the later delete's note is still in the Bin on the server", dig(of(nb, "n1") or {}, "state") == "binned", stored(nb))
            rec("and on the page that asked", [n["id"] for n in nt()["notes"]] == ["n1"], nt())
            other.close()
            # Asked again, now about the delete that is there: it goes.
            if of(nb, "n1"):
                s.click_text("notes:card:0:forever")
                s.click_text("notes:confirm:ok")
                rec("asked again, it goes", s.wait_for(lambda: of(nb, "n1") is None, 15), stored(nb))
            return

        if case == "refused":
            with s.setup():
                nb, gone = notebook("Mine", [note("n1", "Eggs", "six")]), notebook("Gone", [note("g1", "Old", "words")])
                show(nb)
                assert rq.delete(f"{s.base}/api/notes/{gone}").status == 200
                show(nb)
                s.click_text("notes:nav:notebook-bin")
                assert shows("notes:bin:restore:0"), nt()
                first = second_page()
                show(nb)
                s.click_text("notes:nav:notebook-bin")
                s.click_text("notes:bin:forever:0")
                s.click_text("notes:confirm:ok")
                assert s.wait_for(lambda: not js(rq.get(s.base + "/api/notes/bin")).get("items"), 15), rq.get(s.base + "/api/notes/bin").text()
                s.pg.close()
                s.pg = first
                answers = []
                s.pg.on("response", lambda r: answers.append(r.status) if r.url.endswith("/restore") else None)
            s.click_text("notes:bin:restore:0")
            s.need(s.wait_for(lambda: answers, 15), "Restore was answered", answers)
            s.need(answers[0] >= 400, "Restore was refused", answers)
            s.pg.wait_for_timeout(700)
            s.shot(f"{BR}-refused")
            s.click_text("notes:nav:notes")
            write("typed after it")
            rec("what is typed after the refusal is saved", s.wait_for(lambda: "typed after it" in json.dumps(stored(nb)), 15), nt())
            rec("and nothing on the page says otherwise", s.wait_for(idle, 10), nt())
            return

        if case == "label":
            with s.setup():
                nb = notebook("Labels", [note("n1", "Eggs", "six", labels=["Home"]), note("n2", "Milk", "oat", labels=["Home"])], ["Home", "Spare"])
                show(nb)
                s.click_text("notes:edit-labels")
                assert shows("notes:label-row:0:delete")
            s.click_text("notes:label-row:0:delete")
            asked = shows("notes:label-delete:ok", 5)
            s.shot(f"{BR}-label")
            rec("a label on notes asks first", asked and nt()["labels"] == ["Home", "Spare"], nt()["labels"])
            if not asked:
                return
            s.click_text("notes:label-delete:cancel")
            s.pg.wait_for_timeout(1500)
            rec("Cancel keeps it", stored(nb)["labels"] == ["Home", "Spare"] and of(nb, "n1")["labels"] == ["Home"], stored(nb))
            s.click_text("notes:label-row:1:delete")
            rec("a label on no note goes at once", s.wait_for(lambda: stored(nb)["labels"] == ["Home"], 10), stored(nb))
            s.click_text("notes:label-row:0:delete")
            s.click_text("notes:label-delete:ok")
            rec("Delete label takes it off", s.wait_for(lambda: not stored(nb).get("labels") and not of(nb, "n1").get("labels"), 10), stored(nb))
            rec("and the notes stay", sorted(n["text"] for n in stored(nb)["notes"]) == ["oat", "six"], stored(nb))
            return

        if case == "editor":
            with s.setup():
                other = person("oma")
                nb = notebook("Shared", [note("n1", "Eggs", "six")])
                js(rq.put(f"{s.base}/api/notes/{nb}/share", data=json.dumps({"people": {other[0]: "edit"}}), headers=H))
                show(nb)
                to_bin("n1")
                assert s.wait_for(lambda: idle() and of(nb, "n1")["state"] == "binned"), stored(nb)
            s.click_text("notes:nav:bin")
            rec("the owner has both", shows("notes:card:0:forever") and "notes:empty-bin" in targets(), sorted(targets())[:60])
            with s.setup():
                s.ctx.clear_cookies()
                s.sign_in(*other)
                show(nb)
            s.click_text("notes:nav:bin")
            assert shows("notes:card:0:restore"), nt()
            rec("the other person has neither", not {"notes:card:0:forever", "notes:empty-bin"} & set(targets()), sorted(targets())[:60])
            s.click_text("notes:card:0:restore")
            rec("and can restore", s.wait_for(lambda: of(nb, "n1")["state"] == "active", 15), stored(nb))
            return

        if case == "made":
            with s.setup():
                nb = notebook("Old", [note("n1", "Eggs", "six")])
                show(nb)
                s.click_text("notes:new-text")
                s.pg.keyboard.type("typed before", delay=30)
                held = []
                made = []
                s.pg.on("response", lambda r: made.append(r) if r.request.method == "POST" and r.url.endswith("/api/notes") else None)
                s.click_text("notes:new-notebook")
                s.click_text("new:name")
                s.pg.keyboard.press("Control+a")
                s.pg.keyboard.type("Fresh", delay=30)
                s.pg.route(re.compile(r"/api/notes$"), lambda x: held.append(x) if x.request.method == "GET" else x.continue_())
            s.click_text("new:create")
            assert s.wait_for(lambda: held and made, 20), "the list is on its way"
            new = made[0].json()["id"]
            s.pg.wait_for_timeout(700)
            s.shot(f"{BR}-made")
            rec("the old notebook can't be typed in", not {"notes:new-text", "notes:card:0"} & set(targets()), sorted(targets())[:60])
            for x in held:
                x.continue_()
            s.pg.unroute(re.compile(r"/api/notes$"))
            rec("the new notebook opens", s.wait_for(lambda: nt().get("id") == new and idle(), 20), nt())
            rec("the words are in the old one", s.wait_for(lambda: "typed before" in json.dumps(stored(nb)), 10), stored(nb))
            write("typed after")
            rec("words typed now are in the new one", s.wait_for(lambda: "typed after" in json.dumps(stored(new)), 15), stored(new))
            rec("and nothing is in the wrong one", "typed after" not in json.dumps(stored(nb)) and "typed before" not in json.dumps(stored(new)))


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
