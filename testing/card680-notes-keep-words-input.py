#!/usr/bin/env python3
"""Card 680: words in Notes that were lost after a refused save, restore or delete.

Real mouse and keyboard, in SBK_BROWSER (chromium or firefox), each case with a person of its own and two tabs of that person:
 gone     a note is being typed in; the other tab deletes the notebook; typing goes on. Done: the page says it isn't saved, offers to keep the
          text, and the text is still somewhere after a reload.
 restore  a note is in the Bin; the other tab deletes the notebook; here the note is restored. The other tab brings the notebook
          back, "Try again" here: the note is there.
 cut      no network: a note is restored and typed in. Meanwhile the other tab deletes the notebook. The network is back, the
          other tab brings the notebook back, "Try again" here: the note is there with the words.
 refused  the delete of one note is refused twice (500), then the server is well again; what is typed in another note afterwards
          is saved without a click.
Args: [CASES comma].  Run by starbase-browser-kit. Exit 1 on a FAIL."""
import json, os, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = ("gone", "restore", "cut", "refused")
CASES = next((a.split(",") for a in sys.argv[1:] if set(a.split(",")) <= set(ALL)), ALL)
BR = os.environ.get("SBK_BROWSER") or "chromium"
KEEP = "Save my text as a copy"
T = "2026-12-24T06:00:00.000Z"
res = []


def js(r):
    assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
    return r.json()


def run(case):
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        rq = s.ctx.request

        def rec(what, ok, d=""):
            res.append(bool(ok))
            print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:500], flush=True)

        nt = lambda: dig(s.snapshot(), "home", "notes") or {}
        targets = lambda: s.snapshot().get("targets") or {}
        idle = lambda: nt().get("open") and not any(nt().get(k) for k in ("dirty", "pending", "error", "waiting", "itemOps", "opHeld"))

        def everywhere():
            """The text of every note in every notebook of this person."""
            mine = js(rq.get(s.base + "/api/notes"))["rows"]
            return [n["text"] for b in mine for n in js(rq.get(f"{s.base}/api/notes/{b['id']}"))["notes"]]

        def show():
            s.open("drive", path=f"/?test=&notes={nb}")
            assert s.wait_for(lambda: nt().get("id") == nb and idle(), 40), f"the notebook shows: {nt()}"

        def on(page, do):
            """`do` in the other tab, in front; then this one again."""
            mine, s.pg = s.pg, page
            page.bring_to_front()
            try:
                do()
            finally:
                s.pg = mine
                mine.bring_to_front()

        def type_in(nid, words, done=True):
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index(nid)}")
            assert s.wait_for(lambda: nt().get("noteDialog") == nid, 10), nt()
            s.click_text("notes:note-text")
            s.pg.keyboard.press("Control+End")
            s.pg.keyboard.type(words, delay=30)
            s.pg.wait_for_timeout(300)
            if done:
                s.click_text("notes:note-done")

        def delete_book():
            s.click_text("notes:notebook-menu")
            s.click_text("Delete notebook")
            assert s.wait_for(lambda: rq.get(f"{s.base}/api/notes/{nb}").status == 404, 20), nt()

        def undo_book():
            # From the Notebook Bin: the Undo on the message bar is gone after a few seconds.
            s.click_text("notes:nav:notebook-bin")
            assert s.wait_for(lambda: "notes:bin:restore:0" in targets(), 15), sorted(targets())
            s.click_text("notes:bin:restore:0")
            assert s.wait_for(lambda: rq.get(f"{s.base}/api/notes/{nb}").status == 200, 20), nt()

        def restore_note():
            s.click_text("notes:nav:bin")
            assert s.wait_for(lambda: nt().get("view") == "bin" and nt()["notes"], 10), nt()
            s.click_text("notes:card:0:restore")

        def reload():
            s.pg.on("dialog", lambda d: d.accept())
            s.pg.reload()
            s.pg.wait_for_timeout(4000)

        with s.setup():
            u, p = "nia" + secrets.token_hex(3), "pw-" + secrets.token_hex(8)
            admin = s.b.new_context()
            js(admin.request.post(s.base + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=H))
            js(admin.request.post(s.base + "/api/users", data=json.dumps({"username": u, "name": "Nia", "password": p}), headers=H))
            admin.close()
            s.sign_in(u, p)
            nb = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": "Work"}), headers=H))["id"]
            r = rq.get(f"{s.base}/api/notes/{nb}")
            mk = lambda i, t, x: {"id": i, "title": t, "text": x, "state": "active", "created": T, "modified": T}
            body = {**r.json(), "notes": [mk("n1", "Eggs", "six"), mk("n2", "Milk", "oat")]}
            js(rq.put(f"{s.base}/api/notes/{nb}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
            show()
            if case in ("restore", "cut"):
                s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index('n2')}")
                assert s.wait_for(lambda: nt().get("noteDialog") == "n2", 10), nt()
                s.click_text("notes:note-delete")
                assert s.wait_for(lambda: idle() and nt().get("binned") == 1, 20), nt()
            other = s.ctx.new_page()
            if case != "refused":
                on(other, show)

        if case == "gone":
            type_in("n1", " brown", done=False)
            with s.setup():
                # An open note is saved at every pause: only what is typed after the delete is at stake.
                assert s.wait_for(lambda: "six brown" in everywhere(), 15), everywhere()
                on(other, delete_book)
            s.pg.keyboard.type(" and fresh", delay=30)
            s.pg.wait_for_timeout(300)
            s.click_text("notes:note-done")
            rec("the page says it isn't saved", s.wait_for(lambda: nt().get("error"), 20), nt())
            s.shot(f"{BR}-gone")
            s.click_text("notes:retry")
            s.pg.wait_for_timeout(2500)
            # Trying again can't help while the notebook is away.
            s.need(nt().get("error"), "the notebook is still refused")
            keep = next((k for k in ("notes:keep", KEEP) if k in targets()), None)
            rec("it offers to keep the text", keep, nt().get("error"))
            if keep:
                s.click_text(keep)
                rec("and the copy is saved", s.wait_for(lambda: idle() and "six brown and fresh" in everywhere(), 20), nt())
            reload()
            rec("the text is still somewhere after a reload", "six brown and fresh" in everywhere(), everywhere())
            return

        if case == "refused":
            tries = []

            def twice(x):
                tries.append(1)
                if len(tries) > 2:
                    return x.continue_()
                x.fulfill(status=500, content_type="application/json", body='{"error":"That could not be saved. Nothing has been changed; try again."}')

            s.pg.route("**/items/n2/bin*", twice)
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index('n2')}")
            s.click_text("notes:note-delete")
            assert s.wait_for(lambda: nt().get("opHeld"), 20), nt()
            type_in("n1", " brown")
            rec("typed afterwards: saved by itself", s.wait_for(lambda: "six brown" in everywhere(), 20), (everywhere(), nt()))
            s.shot(f"{BR}-refused")
            return

        words = "oat"
        if case == "cut":
            s.pg.route("**/api/notes/**", lambda x: x.abort())
        else:
            with s.setup():
                on(other, delete_book)
        restore_note()
        if case == "cut":
            assert s.wait_for(lambda: nt().get("opHeld"), 20), nt()
            s.click_text("notes:nav:notes")
            assert s.wait_for(lambda: nt().get("view") == "notes" and len(nt()["notes"]) == 2, 10), nt()
            type_in("n2", " and barista")
            words = "oat and barista"
            with s.setup():
                on(other, delete_book)
            s.pg.unroute("**/api/notes/**")
        assert s.wait_for(lambda: nt().get("error"), 60), f"refused: {nt()}"
        s.shot(f"{BR}-{case}")
        with s.setup():
            on(other, undo_book)
        s.click_text("notes:retry")
        s.wait_for(idle, 20)
        s.pg.wait_for_timeout(1500)
        rec("the note is there, or the page still says it isn't saved", words in everywhere() or not idle(), (everywhere(), nt()))
        reload()
        rec("after a reload too", words in everywhere(), everywhere())


for c in CASES:
    run(c)
    Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
