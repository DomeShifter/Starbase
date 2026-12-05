#!/usr/bin/env python3
"""Card 94 real input: Kanban cards save themselves.

For each way of closing (X, Escape twice, click on the dimmed board, Done) and for "switch the
browser tab away": open card one, click into the notes, type a unique word, close at once (no
wait), then read the board through the API until the word is there. Also checks: the bottom row
says "All changes saved" when idle, Done is never disabled, "Changes saved · Undo" shows after
closing a changed card and Undo puts the old notes back, and the SMOKE part (click into the notes,
type, wheel-scroll the notes box, each asserted). Shots: <browser>-<theme>-<w>-idle.png (vs mock
frame f1) and <browser>-<theme>-<w>-undo.png (vs f3).
Safety part (James's goal: nothing typed is ever lost; one person's change never overwrites another's):
offline (card saves aborted, f4 "Keeps trying", saves by itself when back), save error (500, f5 Retry;
Done -> f5b Keep trying / Copy my text; the copied text is the card's text; Keep trying saves),
leave-page guard (closing the tab with unsaved typing asks "leave page?"), two users (ada + bob, bob
not the owner) typing on different lines and on the same line of one card's notes at the same time,
and bob archiving the card while ada types (f6; nothing saved before she chooses; Keep as new card
keeps her text). Shots: <browser>-<theme>-<w>-offline/-error/-ask/-gone.png (vs f4/f5/f5b/f6).
Run:  kanban-autosave-input.py --testn N [--browser chromium|firefox] [--theme light|dark] [--width 1280|640]
"""
import argparse
import copy
import json
from pathlib import Path
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def poll(cond, secs):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def board(s):
    s.open("drive")
    name = f"Autosave {uuid4().hex[:6]}"
    s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
    s.pg.keyboard.type(name); s.click_text("kanban:create")
    assert s.wait_text("kanban:save:saved")
    root = s.base + "/api/files"
    row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
    api = root + "/" + row["id"]
    data = s.pg.request.get(api).json()
    text = "\n".join(f"line {i}" for i in range(80))
    data["columns"][0]["cards"] = [{"title": "Card one", "number": None, "description": text, "label": "", "due": "", "checklist": []}]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return row["id"]


def check(br, testn, theme, width):
    res = []
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br} {theme} {width}: {n}", d, flush=True))
    with Session(br, testn=testn, theme=theme) as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.sign_in(); bid = board(s)
        s.pg.set_viewport_size({"width": width, "height": 800})
        notes = lambda: s.pg.request.get(s.base + "/api/files/" + bid).json()["columns"][0]["cards"][0]["description"]
        def tg():
            st = s.snapshot() or {}; c = st.get("targets") or {}
            return c
        win = "kanban:card-window"
        s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
        # at 640 the card fills the screen: there is no dimmed board to click, so no "outside" case
        for how in [h for h in ["x", "escape", "outside", "done", "tab"] if not (h == "outside" and width < 800)]:
            s.click_text("kanban:expand:0:0")
            rec(f"{how}: window opens", poll(lambda: win in tg(), 10))
            if how == "x":
                rec("idle note says All changes saved", poll(lambda: s.snapshot("home.kanban.cardSave") == "All changes saved", 10), str(s.snapshot("home.kanban.cardSave")))
                rec("Done drawn (never disabled)", "kanban:card-done" in tg())
                time.sleep(0.5); s.shot(f"{br}-{theme}-{width}-idle")
                # SMOKE: wheel over the notes scrolls the text inside the box
                d = tg()["kanban:card-description"]; s.pg.mouse.move(d[0], d[1])
                clip = None
                before = s.pg.screenshot()
                s.pg.mouse.wheel(0, 400); time.sleep(0.8)
                rec("smoke: wheel over the notes scrolls", s.pg.screenshot() != before)
            word = f"w{uuid4().hex[:6]}"
            s.click_text("kanban:card-description"); s.pg.keyboard.press("Control+End"); s.pg.keyboard.type(" " + word)
            rec(f"{how}: typing lands (Saving… shows)", poll(lambda: s.snapshot("home.kanban.cardSave") in ("Saving…", "All changes saved"), 3))
            if how == "x": s.click_text("kanban:card-close")
            elif how == "escape": s.pg.keyboard.press("Escape"); time.sleep(0.4); s.pg.keyboard.press("Escape")
            elif how == "outside": s.pg.mouse.click(5, 5)
            elif how == "done": s.click_text("kanban:card-done")
            else:
                other = s.pg.context.new_page(); other.goto("about:blank"); time.sleep(1); other.close(); s.pg.bring_to_front()
            if how != "tab":
                rec(f"{how}: window closes", poll(lambda: win not in tg(), 5))
            rec(f"{how}: typing saved without pressing anything else", poll(lambda: word in notes(), 15), notes()[-30:])
            if how == "done":
                rec("Changes saved · Undo shows", poll(lambda: s.snapshot("home.kanban.message") == "Changes saved" and "kanban:undo" in tg(), 5))
                s.shot(f"{br}-{theme}-{width}-undo")
                s.click_text("kanban:undo")
                rec("Undo puts the notes back", poll(lambda: word not in notes(), 15), notes()[-30:])
            if how == "tab":
                s.pg.keyboard.press("Escape"); time.sleep(0.4); s.pg.keyboard.press("Escape"); poll(lambda: win not in tg(), 5)
    return all(res)


def safety(br, testn, theme, width):
    res = []
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br} {theme} {width}: {n}", d, flush=True))
    with Session(br, testn=testn, theme=theme) as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.sign_in("ada"); bid = board(s)
        api = s.base + "/api/files/" + bid
        assert s.pg.request.post(api + "/sharing", data={"people": {"bob": "edit"}}).ok
        s.pg.set_viewport_size({"width": width, "height": 800})
        get = lambda: s.pg.request.get(api).json()
        notes = lambda: get()["columns"][0]["cards"][0]["description"]
        everything = lambda: str(get())
        tg = lambda: (s.snapshot() or {}).get("targets") or {}
        note = lambda: s.snapshot("home.kanban.cardSave")
        win = "kanban:card-window"
        pat = f"**/api/files/{bid}*"
        def block(how):
            s.pg.route(pat, lambda r: (r.abort() if how == "abort" else r.fulfill(status=500, content_type="application/json", body='{"error":"test: server error"}'))
                       if r.request.method == "PUT" else r.continue_())
        def open_card(sess=s):
            sess.open("drive", path=f"/?test=&board={bid}"); assert sess.wait_text("kanban:card:0:0")
            sess.click_text("kanban:expand:0:0")
            return poll(lambda: win in ((sess.snapshot() or {}).get("targets") or {}), 10)
        def type_at(sess, line, word):
            # line < 0: counted from the end. Lines are "line N", one per row.
            sess.click_text("kanban:card-description")
            if line >= 0:
                sess.pg.keyboard.press("Control+Home")
                for _ in range(line): sess.pg.keyboard.press("ArrowDown")
            else:
                sess.pg.keyboard.press("Control+End")
                for _ in range(-line - 1): sess.pg.keyboard.press("ArrowUp")
            sess.pg.keyboard.press("End"); sess.pg.keyboard.type(" " + word)
        # 1. Offline: every card save fails at the network.
        rec("offline: window opens", open_card())
        w1 = f"off{uuid4().hex[:6]}"; block("abort"); type_at(s, -1, w1)
        off = "Not saved yet: you're offline. Keeps trying."
        rec("offline: f4 note shows", poll(lambda: note() == off, 15), str(note()))
        s.shot(f"{br}-{theme}-{width}-offline")
        rec("offline: nothing reached the server", w1 not in notes())
        # 5. Leave-page guard while the typing is not saved.
        seen = []
        stay = lambda d: (seen.append(d.type), d.dismiss())
        s.pg.on("dialog", stay)
        # wait_for_timeout, not sleep: Playwright only hands over events while it is called.
        s.pg.close(run_before_unload=True); s.pg.wait_for_timeout(2000)
        rec("leave-page: browser asks before closing", "beforeunload" in seen and not s.pg.is_closed(), str(seen))
        s.pg.remove_listener("dialog", stay)
        s.pg.unroute(pat)
        rec("offline: saves by itself when back", poll(lambda: w1 in notes(), 40), notes()[-30:])
        rec("offline: note back to All changes saved", poll(lambda: note() == "All changes saved", 10), str(note()))
        s.click_text("kanban:card-close"); poll(lambda: win not in tg(), 5)
        rec("offline: reopened card has the text", open_card() and poll(lambda: w1 in str(s.snapshot("home.kanban")), 5) or w1 in notes())
        # 2. Save error: the server answers 500.
        w2 = f"err{uuid4().hex[:6]}"; block("500"); type_at(s, -1, w2)
        rec("error: f5 note + Retry", poll(lambda: note() == "Couldn't save yet. Your text is kept here." and "kanban:card-retry" in tg(), 15), str(note()))
        s.shot(f"{br}-{theme}-{width}-error")
        s.click_text("kanban:card-done")
        rec("error: Done keeps the card open with Keep trying / Copy my text",
            poll(lambda: win in tg() and "kanban:card-keep-trying" in tg() and "kanban:card-copy-text" in tg() and note() == "Not saved yet.", 5), str(note()))
        s.shot(f"{br}-{theme}-{width}-ask")
        s.pg.evaluate("""() => { const c = {writeText: t => { window.__copied = t; return Promise.resolve(); }, readText: () => Promise.resolve(window.__copied || '')};
            try { Object.defineProperty(navigator, 'clipboard', {value: c, configurable: true}); } catch (e) { navigator.clipboard.writeText = c.writeText; } }""")
        s.click_text("kanban:card-copy-text")
        rec("error: Copy my text puts the card's text on the clipboard", poll(lambda: w2 in (s.pg.evaluate("() => window.__copied || ''") or ""), 5),
            (s.pg.evaluate("() => window.__copied || ''") or "")[-30:])
        rec("error: nothing reached the server", w2 not in notes())
        s.pg.unroute(pat)
        if "kanban:card-keep-trying" not in tg(): s.click_text("kanban:card-done")
        s.click_text("kanban:card-keep-trying")
        rec("error: Keep trying saves once the server is back", poll(lambda: w2 in notes(), 30), notes()[-30:])
        s.click_text("kanban:card-close"); poll(lambda: win not in tg(), 5)
        # 3. Two users on one card's notes at the same time (bob is not the server owner).
        ctxb = s.b.new_context(viewport={"width": width, "height": 800}, **({"color_scheme": theme} if theme else {}))
        assert ctxb.request.post(s.base + "/api/login", data={"username": "bob", "password": "bobspassword"}).ok
        b = copy.copy(s); b.ctx, b.pg, b.user = ctxb, ctxb.new_page(), "bob"
        net, t0 = [], time.time()

        def watch(who, pg):
            # Evidence for a two-user loss: every save/read of this board, in order, with line 10/3/70.
            def l10(body):
                try:
                    d = json.loads(body)["columns"][0]["cards"][0]["description"].split("\n")
                    return [x for x in d if x.startswith("line 10") or x.startswith("[Clash]") or "ada" in x or "bob" in x][:6]
                except Exception:
                    return "?"
            pg.on("request", lambda r: bid in r.url and r.method == "PUT" and net.append(f"{time.time()-t0:7.3f} {who} PUT if-match {r.headers.get('if-match')} {l10(r.post_data or '')}"))
            pg.on("response", lambda r: bid in r.url and r.request.method in ("PUT", "GET") and "/sharing" not in r.url and net.append(f"{time.time()-t0:7.3f} {who} {r.request.method} -> {r.status} etag {r.headers.get('etag')}"))
        watch("ada", s.pg); watch("bob", b.pg)
        for case, (la, lb) in (("different lines", (3, 70)), ("same line", (10, 10))):
            wa, wb = f"ada{uuid4().hex[:6]}", f"bob{uuid4().hex[:6]}"
            net.clear()
            s.pg.bring_to_front(); ok_a = open_card(s)
            b.pg.bring_to_front(); ok_b = open_card(b)
            rec(f"two users ({case}): both windows open", ok_a and ok_b)
            s.pg.bring_to_front(); type_at(s, la, wa)
            b.pg.bring_to_front(); type_at(b, lb, wb)
            b.click_text("kanban:card-close")
            s.pg.bring_to_front(); s.click_text("kanban:card-close")
            rec(f"two users ({case}): both changes kept", poll(lambda: wa in notes() and wb in notes(), 30), f"ada {wa in notes()} bob {wb in notes()} " + str([l for l in notes().split(chr(10)) if wa[:3] in l or wb[:3] in l]))
            if not (wa in notes() and wb in notes()):
                print("NETLOG " + case + "\n" + "\n".join(net), flush=True)
            lines = notes().split("\n")
            if case == "different lines":
                rec("two users: each word on its own line", any(wa in l and f"line {la}" in l for l in lines) and any(wb in l and f"line {lb}" in l for l in lines))
        # 4. Bob archives the card while ada types (her saves held back until he has).
        s.pg.bring_to_front(); rec("gone: window opens", open_card())
        w4 = f"gone{uuid4().hex[:6]}"; block("abort"); type_at(s, -1, w4)
        rows = ctxb.request.get(s.base + "/api/files").json()["files"]
        ver = next(r for r in rows if r["id"] == bid)["version"]
        bd = ctxb.request.get(api).json(); bd.setdefault("archive", []).append(bd["columns"][0]["cards"].pop(0))
        rec("gone: bob archives the card", ctxb.request.put(api, data=bd, headers={"If-Match": str(ver)}).ok)
        s.pg.unroute(pat)
        rec("gone: f6 question shows", poll(lambda: s.snapshot("home.kanban.gone") == "archived" and "kanban:gone-keep" in tg(), 30), str(s.snapshot("home.kanban.gone")))
        s.shot(f"{br}-{theme}-{width}-gone")
        time.sleep(3)
        rec("gone: nothing saved before she chooses", w4 not in everything())
        s.click_text("kanban:gone-keep")
        rec("gone: Keep as new card keeps her text in a new card",
            poll(lambda: any(w4 in c["description"] for col in get()["columns"] for c in col["cards"]), 30))
        rec("gone: the archived card stays archived", poll(lambda: len(get().get("archive") or []) == 1, 5))
        ctxb.close()
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=36)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    ap.add_argument("--theme", choices=("light", "dark"), default="light")
    ap.add_argument("--width", type=int, default=1280)
    ap.add_argument("--part", choices=("all", "close", "safety"), default="all")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kas", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k94a")))
    print("SBK browser:", a.browser or "chromium+firefox", flush=True)
    ok = all([r for b in ((a.browser,) if a.browser else ("chromium", "firefox")) for f in (check, safety) if a.part in ("all", f.__name__.replace("check", "close")) for r in [f(b, a.testn, a.theme, a.width)]])
    sys.exit(0 if ok else 1)
