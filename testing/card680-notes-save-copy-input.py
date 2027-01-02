#!/usr/bin/env python3
"""Card 680: "Save my text as a copy" in Notes, for a save that the server refuses for good.

Real mouse and keyboard, in SBK_BROWSER (chromium or firefox), each case with new people of its own:
 deleted  the notebook is deleted elsewhere while a note is being typed in. More words are in the "Take a note" box, typed
          without a pause up to the click, and the keys go on after it. The copy opens with all of them, and a reload shows it.
 compose  the same with an accent and with Japanese, half composed at the click (Chromium: Firefox lets no script compose).
 lost     the answers to the create and then to the save are lost: pressed again each time, there is one notebook, with each
          note once and the last words.
 leave    Back during the run asks, and Keep editing ends in the copy. Closing the tab during the run asks too.
 shared   somebody else's notebook (the server calls it too big: that answer is made by the script). It can still be edited:
          the copy is the person's own, the owner can't see it, and the old notebook is as it was.
 other    "New notebook" is used while the copy is being made: the copy opens all the same and stays open.
 away     access is taken away while the person is typing: no button, also after "New notebook", and the words stay on the page,
          which says that they are only there.
 view     the same when the person may only view it from then on.
 late     access is taken away when the button is there already: no notebook is made, and it says why, and that the words are only there.
Args: [CASES comma] [dark].  Run by starbase-browser-kit. Exit 1 on a FAIL."""
import json, os, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = ("deleted", "compose", "lost", "leave", "other", "shared", "away", "view", "late")
CASES = next((a.split(",") for a in sys.argv[1:] if set(a.split(",")) <= set(ALL)), ALL)
BR = os.environ.get("SBK_BROWSER") or "chromium"
T = "2026-12-24T06:00:00.000Z"
BUTTON = "notes:keep"
ONLY_HERE = "What you typed isn't saved: it is only on this page. Copy it before you leave."
DARK = "dark" in sys.argv[1:]
res = []


def js(r):
    assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
    return r.json()


def run(case, compose=None):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="dark" if DARK else "light") as s:
        rq = s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:600], flush=True)
            return ok

        nt = lambda: dig(s.snapshot(), "home", "notes") or {}
        targets = lambda: s.snapshot().get("targets") or {}
        idle = lambda: nt().get("open") and not any(nt().get(k) for k in ("dirty", "pending", "error", "waiting", "itemOps", "opHeld"))
        keys = lambda words: s.pg.keyboard.type(words, delay=25)
        rows = lambda who: js(who.get(s.base + "/api/notes"))["rows"]
        read = lambda who, i: js(who.get(f"{s.base}/api/notes/{i}"))["notes"]
        copies = lambda: [r for r in rows(rq) if r["role"] == "owner" and "(conflicted copy)" in r["name"]]
        texts = lambda: sorted(n["text"] for r in copies() for n in read(rq, r["id"]) if n["state"] != "binned")
        opened = lambda: nt().get("id") != nb and idle()

        def person(name):
            u, p = name + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            admin = s.b.new_context()
            js(admin.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": name.title(), "password": p}), headers=H))
            admin.close()
            return u, p

        def notebook(who):
            i = js(who.post(s.base + "/api/notes", data=json.dumps({"name": "Work"}), headers=H))["id"]
            r = who.get(f"{s.base}/api/notes/{i}")
            mk = lambda n, t, x: {"id": n, "title": t, "text": x, "state": "active", "created": T, "modified": T}
            body = {**r.json(), "notes": [mk("n1", "Eggs", "six"), mk("n2", "Milk", "oat")]}
            js(who.put(f"{s.base}/api/notes/{i}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            return i

        def show(i):
            if case == "leave":
                # From Drive, so that Back has somewhere to go.
                s.open("drive")
                s.click_text("bar:logo")
                assert s.wait_for(lambda: "bar:app:notes" in targets(), 10), sorted(targets())
                s.click_text("bar:app:notes")
            else:
                s.open("drive", path=f"/?test=&notes={i}")
            assert s.wait_for(lambda: nt().get("id") == i and idle(), 40), f"the notebook shows: {nt()}"

        def open_note(nid):
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index(nid)}")
            assert s.wait_for(lambda: nt().get("noteDialog") == nid, 10), nt()
            s.click_text("notes:note-text")
            s.pg.keyboard.press("Control+End")

        def type_in(words, meanwhile=lambda: None):
            """Words in the note "Milk"; `meanwhile` happens in the middle of them."""
            open_note("n2")
            keys(words[:4])
            meanwhile()
            keys(words[4:])
            s.pg.wait_for_timeout(300)
            s.click_text("notes:note-done")

        def delete_book():
            r = rq.delete(f"{s.base}/api/notes/{nb}")
            assert r.ok and rq.get(f"{s.base}/api/notes/{nb}").status == 404, (r.status, r.text()[:200])

        def press():
            """The button, as soon as it is there."""
            if not s.wait_for(lambda: BUTTON in targets(), 20):
                return rec("the button is there", False, nt())
            s.click_text(BUTTON)
            return True

        with s.setup():
            me = person("nia")
            s.sign_in(*me)
            owner = rq
            if case in ("shared", "away", "view", "late"):
                ann = person("ann")
                other = s.b.new_context()
                owner = other.request
                js(owner.post(s.base + "/api/login", data=json.dumps({"username": ann[0], "password": ann[1]}), headers=H))
            nb = notebook(owner)
            share = lambda people: js(owner.put(f"{s.base}/api/notes/{nb}/share", data=json.dumps({"people": people}), headers=H))

            def withdraw():
                share({me[0]: "remove"})
                assert rq.get(f"{s.base}/api/notes/{nb}").status == 404, "access is gone"

            if owner is not rq:
                share({me[0]: "edit"})
            show(nb)

        def too_big(x):
            if x.request.method == "PUT":
                x.fulfill(status=413, content_type="application/json", body=json.dumps({"error": "That notebook is too big to save (25 MB at most)."}))
            else:
                x.continue_()

        if case in ("shared", "late"):
            s.pg.route(f"**/api/notes/{nb}", too_big)
            type_in(" and barista")
            if case == "late":
                if not rec("the button is there", s.wait_for(lambda: BUTTON in targets(), 20), nt()):
                    return
                withdraw()
                press()
                rec("it says why", s.wait_for(lambda: nt().get("bar") == "This notebook isn't available to you any more. " + ONLY_HERE, 20), nt())
                rec("no notebook is made, and the button is gone", copies() == [] and BUTTON not in targets(), (copies(), sorted(targets())))
                rec("the words stay on the page", any(n["text"] == "oat and barista" for n in nt()["notes"]) and nt().get("dirty"), nt())
                s.shot(f"{BR}-late")
                return
            if not press():
                return
            rec("the copy opens", s.wait_for(opened, 30), nt())
            rec("it has the changed note only", texts() == ["oat and barista"], texts())
            mine = copies()
            rec("the owner can't see it", len(mine) == 1 and mine[0]["id"] not in [r["id"] for r in rows(owner)] and owner.get(f"{s.base}/api/notes/{mine[0]['id']}").status == 404, (mine, rows(owner)))
            rec("the old notebook is as it was", sorted(n["text"] for n in read(owner, nb)) == ["oat", "six"], read(owner, nb))
            return

        if case in ("away", "view"):
            bar = ("That notebook isn't available to you. " if case == "away" else "You can only view this notebook now. ") + ONLY_HERE
            type_in(" and barista", withdraw if case == "away" else lambda: share({me[0]: "view"}))
            rec("the save is refused", s.wait_for(lambda: nt().get("error") or nt().get("waiting"), 20), nt())
            s.pg.wait_for_timeout(1500)
            rec("it says that the words are only here", nt().get("bar") == bar, nt())
            rec("no button", not nt().get("canKeep") and BUTTON not in targets(), sorted(targets()))
            if "notes:new-notebook" in targets():
                s.click_text("notes:new-notebook")
                s.pg.wait_for_timeout(500)
                keys("Mine")
                s.pg.keyboard.press("Enter")
                s.pg.wait_for_timeout(3000)
            here = nt().get("id") == nb
            rec("nor after New notebook", not nt().get("canKeep") and BUTTON not in targets(), nt())
            rec("the words stay on the page", here and any(n["text"] == "oat and barista" for n in nt()["notes"]), nt())
            rec("still said", nt().get("bar") == bar, nt())
            s.shot(f"{BR}-{case}")
            return

        type_in(" and barista", delete_book)

        if case in ("deleted", "compose"):
            want = "eggs and ham and cheese"
            if not s.wait_for(lambda: BUTTON in targets(), 20):
                return rec("the button is there", False, nt())
            s.shot(f"{BR}-{case}-before")
            s.click_text("notes:new-text")
            if compose:
                half, want = compose
                cdp = s.ctx.new_cdp_session(s.pg)
                keys("eggs ")
                cdp.send("Input.imeSetComposition", {"text": half, "selectionStart": len(half), "selectionEnd": len(half)})
                s.pg.wait_for_timeout(150)
            else:
                keys(want)
            s.click_text(BUTTON)
            if not compose:
                keys(" too late")
            rec("the copy opens", s.wait_for(opened, 30), nt())
            got = texts()
            rec("all words are in it", any(t.startswith(want) for t in got) and "oat and barista" in got and len(got) == 2, got)
            rec("it says so", "What you typed is saved as" in json.dumps(s.snapshot(), ensure_ascii=False), nt())
            rec("one notebook is made", len(copies()) == 1, copies())
            s.shot(f"{BR}-{case}")
            s.pg.reload()
            shown = lambda: sorted(n["text"] for n in nt().get("notes") or [])
            rec("a reload shows the copy", s.wait_for(lambda: opened() and shown() == got, 40), nt())
            return

        if case == "lost":
            lost = []

            def no_answer(x):
                if x.request.method in lost:
                    lost.remove(x.request.method)
                    x.fetch()
                    x.abort()
                else:
                    x.continue_()

            s.pg.route("**/api/notes**", no_answer)
            s.pg.route("**/api/notes/**", no_answer)
            for method, more in (("POST", " one"), ("PUT", " two")):
                lost.append(method)
                if not press():
                    return
                rec(f"{method} without an answer: it says so", s.wait_for(lambda: not lost and not nt().get("copying") and "A copy couldn't be made" in (nt().get("error") or nt().get("waiting") or ""), 30), nt())
                rec(f"{method}: one notebook", not lost and len(copies()) == 1, (lost, copies()))
                # The old notebook's own save must not take the turn.
                open_note("n2")
                keys(more)
                s.pg.wait_for_timeout(300)
                s.click_text("notes:note-done")
            if press():
                rec("the copy opens", s.wait_for(opened, 30), nt())
                rec("one notebook, one note, the last words", len(copies()) == 1 and texts() == ["oat and barista one two"], (copies(), texts()))
            return

        if case == "other":
            held = []

            def hold_save(x):
                if x.request.method == "PUT" and nb not in x.request.url:
                    held.append(x)
                else:
                    x.continue_()

            s.pg.route("**/api/notes/**", hold_save)
            if not press():
                return
            assert s.wait_for(lambda: held, 20), nt()
            s.click_text("notes:new-notebook")
            assert s.wait_for(lambda: nt().get("newNotebookDialog"), 10), nt()
            s.pg.wait_for_timeout(300)
            keys("Mine")
            s.pg.keyboard.press("Enter")
            rec("the other notebook is made meanwhile", s.wait_for(lambda: any(r["name"] == "Mine" for r in rows(rq)) and not nt().get("newNotebookDialog"), 20), rows(rq))
            s.pg.wait_for_timeout(1500)
            held[0].continue_()
            copy = copies()[0]["id"]
            rec("the copy opens", s.wait_for(lambda: opened() and nt().get("id") == copy, 30), nt())
            s.pg.wait_for_timeout(2500)
            rec("and stays open, with the words", nt().get("id") == copy and texts() == ["oat and barista"], (nt(), texts()))
            return

        if case == "leave":
            held = []

            def hold(x):
                if x.request.method == "POST":
                    held.append(x)
                else:
                    x.continue_()

            s.pg.route("**/api/notes", hold)
            if not press():
                return
            assert s.wait_for(lambda: held, 20), nt()
            rec("nothing can be typed or pressed meanwhile", not {BUTTON, "notes:retry", "notes:new-text", "notes:card:0"} & set(targets()), sorted(targets()))
            s.shot(f"{BR}-leave-run")
            asked = []
            s.pg.on("dialog", lambda d: (asked.append(d.type), d.dismiss()))
            s.pg.close(run_before_unload=True)
            s.wait_for(lambda: asked or s.pg.wait_for_timeout(200), 5)
            rec("closing the tab asks", asked == ["beforeunload"] and not s.pg.is_closed(), asked)
            s.pg.go_back(wait_until="commit")
            rec("Back asks", s.wait_for(lambda: "notes:stay" in targets(), 15), (sorted(targets()), asked))
            held[0].continue_()
            s.pg.wait_for_timeout(2500)
            rec("the page doesn't change under the question", nt().get("id") == nb and "notes:stay" in targets(), nt())
            s.click_text("notes:stay")
            rec("Keep editing: the copy opens", s.wait_for(opened, 30) and texts() == ["oat and barista"], (nt(), texts()))


for c in CASES:
    if c == "compose":
        if BR != "chromium":
            print(f"SKIPPED [{BR}] compose: only Chromium lets a script compose", flush=True)
            continue
        ways = [("´", "eggs "), ("にほん", "eggs にほん")]
    else:
        ways = [None]
    for w in ways:
        run(c, w)
        Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
