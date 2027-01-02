#!/usr/bin/env python3
"""Card 680: words in Notes that were lost when a note was brought back.

Real mouse and keyboard, in SBK_BROWSER (chromium or firefox), each case with a person of its own:
 restore  a note is in the Bin; the other tab deletes the notebook; here the note is restored. The other tab brings the notebook
          back: the note is there, out of the Bin.
 cut      no network: a note is restored and typed in. Meanwhile the other tab deletes the notebook. The network is back, the
          other tab brings the notebook back: the note is there with the words.
 empty    a slow server: a note is deleted, Undo, typed in, and the Bin is emptied before the server's answers are in. The Bin
          doesn't show the note, and it stays with the words.
Args: [CASES comma].  Run by starbase-browser-kit. Exit 1 on a FAIL."""
import json, os, secrets, sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = ("restore", "cut", "empty")
CASES = next((a.split(",") for a in sys.argv[1:] if set(a.split(",")) <= set(ALL)), ALL)
BR = os.environ.get("SBK_BROWSER") or "chromium"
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
            """The text of every note of this person that isn't in a Bin."""
            mine = js(rq.get(s.base + "/api/notes"))["rows"]
            return [n["text"] for b in mine for n in js(rq.get(f"{s.base}/api/notes/{b['id']}"))["notes"] if n["state"] != "binned"]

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
            if case != "empty":
                other = s.ctx.new_page()
                on(other, show)

        if case == "empty":
            kept = []

            def slow(x):
                # The server does it at once; its answer comes when the case says so.
                if len(kept) < 2:
                    kept.append((x, x.fetch()))
                else:
                    x.continue_()

            def answer(i):
                assert s.wait_for(lambda: len(kept) > i, 20), nt()
                kept[i][0].fulfill(response=kept[i][1])

            s.pg.route("**/items/n2/*", slow)
            s.click_text(f"notes:card:{[n['id'] for n in nt()['notes']].index('n2')}")
            assert s.wait_for(lambda: nt().get("noteDialog") == "n2", 10), nt()
            s.click_text("notes:note-delete")
            s.click_text("message:undo")
            assert s.wait_for(lambda: len(nt()["notes"]) == 2, 10), nt()
            type_in("n2", " and barista")
            answer(0)
            assert s.wait_for(lambda: len(kept) > 1, 20), f"the Undo is on its way: {nt()}"
            s.click_text("notes:nav:bin")
            assert s.wait_for(lambda: nt().get("view") == "bin", 10), nt()
            s.pg.wait_for_timeout(500)
            s.shot(f"{BR}-empty")
            rec("the Bin doesn't show the note that was brought back", nt()["notes"] == [], nt())
            if "notes:empty-bin" in targets():
                s.click_text("notes:empty-bin")
                s.click_text("notes:confirm:ok")
            answer(1)
            s.wait_for(idle, 20)
            rec("the note is there with its words", s.wait_for(lambda: "oat and barista" in everywhere(), 10), (everywhere(), nt()))
            reload()
            rec("after a reload too", "oat and barista" in [n["text"] for n in nt().get("notes") or []], nt())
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
        s.pg.wait_for_timeout(500)
        held = lambda: "isn't available" in (nt().get("error") or nt().get("waiting") or "")
        assert s.wait_for(lambda: held() or not nt().get("itemOps"), 60), f"answered: {nt()}"
        rec("the page says why the restore waits", held(), nt())
        s.shot(f"{BR}-{case}")
        with s.setup():
            on(other, undo_book)
        rec("once the notebook is back it is sent again without a click", s.wait_for(idle, 40), nt())
        if "notes:retry" in targets():
            s.click_text("notes:retry")
            s.wait_for(idle, 20)
        rec("the note is there", s.wait_for(lambda: words in everywhere(), 5), (everywhere(), nt()))
        reload()
        rec("after a reload too", words in everywhere(), everywhere())


for c in CASES:
    run(c)
    Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
