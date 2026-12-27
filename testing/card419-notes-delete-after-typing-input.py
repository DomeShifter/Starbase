#!/usr/bin/env python3
"""Card 419: words typed in a note and the note deleted at once: the Bin holds all of them, after a reload and in another tab.

In SBK_BROWSER (chromium or firefox), each case with a new notebook (notes n1 and n2), real mouse and keyboard:
 window  type in the open note, then its own Delete, nothing in between
 slow    type, Done, open again, Delete, while the first save has no answer yet (it is held until 2 seconds after the delete)
 lost    as window; the server stores the first save, but its answer never arrives
 away    no network: a NEW note, typed and deleted; then the network is back
 undo    as window, with Undo at once: the note is on the wall with all its words
 refused as window; the saves are refused: nothing is deleted on the server, the page says so and asks before it closes;
         then "Try again"
 hang    as window; the first save never gets an answer: after 15 seconds it goes again by itself
Args: [CASES comma].  Run by starbase-browser-kit. Exit 1 on a FAIL."""
import json, os, secrets, sys, time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
H = {"content-type": "application/json"}
ALL = "window,slow,lost,away,undo,refused,hang"
CASES = next((a for a in sys.argv[1:] if a.split(",")[0] in ALL.split(",")), ALL).split(",")
BR = os.environ.get("SBK_BROWSER") or "chromium"
res = []


def run(s, case):
    pg, rq = s.pg, s.ctx.request

    def rec(what, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"[{BR}] {case}: {what}", "" if ok else str(d)[:600], flush=True)

    def js(r):
        assert r.status in (200, 201), (r.url, r.status, r.text()[:200])
        return r.json()

    def notes(page=None):
        if page is None:
            return dig(s.snapshot(), "home", "notes") or {}
        mine, s.pg = s.pg, page
        try:
            return dig(s.snapshot(), "home", "notes") or {}
        finally:
            s.pg = mine

    w = " qq" + secrets.token_hex(4)
    with s.setup():
        B = js(rq.post(s.base + "/api/notes", data=json.dumps({"name": f"Beta {case} {secrets.token_hex(2)}"}), headers=H))["id"]
        r = rq.get(f"{s.base}/api/notes/{B}")
        t = "2026-12-24T06:00:00Z"
        mk = lambda i, x: {"id": i, "title": i, "text": x, "state": "active", "created": t, "modified": t}
        body = {**r.json(), "notes": [mk("n1", "start one"), mk("n2", "start two")]}
        js(rq.put(f"{s.base}/api/notes/{B}", data=json.dumps(body), headers={**H, "If-Match": r.headers["etag"].strip('"')}))
        stored = lambda: {n["id"]: (n["state"], n["text"]) for n in js(rq.get(f"{s.base}/api/notes/{B}"))["notes"]}
        s.open("drive", path=f"/?test=&notes={B}")
        assert s.wait_for(lambda: notes().get("id") == B and notes().get("open"), 30), "the notebook shows"

        url, puts, held = f"**/api/notes/{B}", [], []

        def on_put(route):
            """What the page's saves meet; everything else goes on."""
            if route.request.method != "PUT":
                return route.continue_()
            puts.append(time.time())
            first = len(puts) == 1
            if case == "slow" and first:
                return held.append(route)
            if case == "lost" and first:
                route.fetch()
                return route.abort()
            if case == "refused":
                return route.fulfill(status=507, content_type="application/json", body='{"error":"The disk is full."}')
            if case == "hang" and first:
                return None
            return route.continue_()

        def open_note(nid):
            i = [n["id"] for n in notes()["notes"]].index(nid)
            s.click_text(f"notes:card:{i}")
            assert s.wait_for(lambda: notes().get("noteDialog") == nid, 15), "the note is open"

        def type_in(nid):
            open_note(nid)
            s.click_text("notes:note-text")
            pg.keyboard.press("Control+End")
            pg.keyboard.type(w, delay=30)

        pg.route(url, on_put)
        nid, words = "n1", "start one" + w

    # The person.
    if case == "away":
        with s.setup():
            pg.route("**/api/notes/**", lambda x: x.abort())
        s.click_text("notes:new-text")
        pg.keyboard.type(w.strip(), delay=30)
        s.click_text("notes:add")
        assert s.wait_for(lambda: any(n["text"] == w.strip() for n in notes()["notes"]), 10), "the new note is on the wall"
        nid, words = next(n["id"] for n in notes()["notes"] if n["text"] == w.strip()), w.strip()
        open_note(nid)
    else:
        type_in("n1")
        if case == "slow":
            s.click_text("notes:note-done")
            open_note("n1")
    s.click_text("notes:note-delete")
    gone = s.wait_for(lambda: nid not in [n["id"] for n in notes()["notes"]], 2, 0.1)
    rec("off the wall at once", gone, notes())
    if case == "undo":
        s.click_text("message:undo")
    s.shot(f"{BR}-{case}-deleted")
    if case == "slow":
        s.need(held, "the first save was on its way when the note was deleted")
        pg.wait_for_timeout(2000)
        held.pop().continue_()
    if case == "refused":
        rec("the page says what isn't saved", s.wait_for(lambda: notes().get("error") == "The disk is full.", 10), notes())
        pg.wait_for_timeout(2000)
        rec("nothing is deleted without its words", stored()["n1"] == ("active", "start one"), stored())
        asks = pg.evaluate("() => { const e = new Event('beforeunload', {cancelable: true}); window.dispatchEvent(e); return e.defaultPrevented }")
        rec("closing the tab asks first", asks)
        s.shot(f"{BR}-refused-bar")
        pg.unroute(url)
        s.click_text("notes:retry")
    if case == "away":
        pg.wait_for_timeout(3000)
        rec("the page says it isn't saved", notes().get("waiting") or notes().get("error"), notes())
        pg.unroute("**/api/notes/**")

    want = ("active" if case == "undo" else "binned", words)
    rec("the server has every word", s.wait_for(lambda: stored().get(nid) == want, 45), (stored(), notes()))
    calm = lambda: not any(notes().get(k) for k in ("dirty", "pending", "error", "waiting", "itemOps", "opHeld"))
    rec("nothing waits any more", s.wait_for(calm, 45), notes())
    rec("the other notes are as they were", stored()["n2"] == ("active", "start two"), stored())
    if case == "hang":
        rec("sent again after about 15 seconds", len(puts) > 1 and 14 < puts[1] - puts[0] < 25, puts)
    with s.setup():
        pg.unroute(url)

    # A reload, and another tab: what the person sees there.
    def shows(page):
        mine, s.pg = s.pg, page
        try:
            assert s.wait_for(lambda: notes().get("id") == B and notes().get("open"), 30), "the notebook shows"
            if case != "undo":
                s.click_text("notes:nav:bin")
                assert s.wait_for(lambda: notes().get("view") == "bin", 10), "the Bin shows"
            return [n["text"] for n in notes()["notes"] if n["id"] == nid], s.shot(f"{BR}-{case}-{'again' if page is mine else 'tab'}")
        finally:
            s.pg = mine

    pg.reload()
    seen, _ = shows(pg)
    rec("after a reload it is there with every word", seen == [words], seen)
    if case in ("window", "undo"):
        tab = s.ctx.new_page()
        tab.goto(f"{s.base}/?test=&notes={B}")
        seen, _ = shows(tab)
        rec("in another tab too", seen == [words], seen)
        tab.close()


for c in CASES:
    with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE"), theme="light") as s:
        s.sign_in("ada", "adapassword")
        run(s, c)
    Session._open = False
print(f"{sum(res)}/{len(res)} passed")
sys.exit(0 if res and all(res) else 1)
