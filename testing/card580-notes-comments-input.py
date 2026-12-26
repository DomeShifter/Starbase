#!/usr/bin/env python3
"""Card 580: two people write notes and comments on the same cells, with the real mouse and keyboard; nobody's words disappear.
After each part both screens and the downloaded .xlsx hold the same words.
 1 a comment on a cell with a note: one thread, both texts; Ctrl+Z brings the note back
 2 a note changed while Ben writes in it: both texts in the note, and he is told; only looked at: Ada's stays
 3 at the same moment (Ben's connection is slow): two first comments, two first notes; an edit of a comment Ada just changed is
   refused and his text is on screen
 4 a reply being written while the connection is lost for a while is still sent
 5 the comment's three-dot menu: the right end of Edit works, Escape closes only the menu
 6 a drop-down with one item shows it
 7 Ada takes Ben's access away while his comment waits: his words are in the message
 8 Ada puts in a row while Ben writes a note: it stays with its cell; she deletes the row of the thread he replies to, one just like it
   comes in its place: his words are on screen and not in that one; a delete that did not see a reply leaves the comment
 9 Ben's words in Ada's note are not shown as Ada's; the row moves while Ben has no connection; a second tab of Ben's
11 Ada undoes a row she put in while Ben writes a note: it never lands on another cell
12 Ben deletes a note Ada just changed or commented on (right-click with the menu open; without a connection; several at once): it
   stays, he is told and sees her words, a second Delete works; Ctrl+Z brings back what went
10 a page from before this change is told to load again and changes nothing; the browser asks first when something is typed in it
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card580-notes-comments-input.py [dark]
Exit 1 on any FAIL, 3 when the test itself is broken."""
import io, json, os, re, secrets, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
FAILS = []
DARK = "dark" in sys.argv[1:]
# The live connection: `__lagOut` holds what this side sends, `__down` lets no new connection through.
SHIM = r"""(() => { const W = window.WebSocket, send = W.prototype.send;
 window.__lagOut = 0; window.__down = false; window.__live = null; window.__welcomes = 0;
 window.WebSocket = new Proxy(W, { construct(t, a) { const s = window.__down ? new t('ws://127.0.0.1:9/') : new t(...a);
   s.addEventListener('message', e => { if (typeof e.data !== 'string' || e.data.includes('"welcome"')) window.__welcomes++; }); return s; } });
 W.prototype.send = function (d) { if (typeof d === 'string' && d.includes('"hello"')) window.__live = this;
   if (window.__old && typeof d === 'string' && d.includes('"hello"')) d = d.replace(/"protocol":\d+/, '"protocol":11');
   if (!window.__lagOut) return send.call(this, d); setTimeout(() => { try { send.call(this, d); } catch (e) {} }, window.__lagOut); }; })();"""


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:600], flush=True)
    if not ok: FAILS.append(what)
    return ok


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def wait(fn, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.2)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, name, /, **params):
    r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
    if "err" in r: invalid(f"command {name}: {r}")


def at(p, c):
    run(p, "selection.set", range=c)
    if not wait(lambda: state(p).get("active") == c, 8): invalid(f"{c} is not the active cell")


def words(p, c):
    """What the cell holds: ("note", text) or ("thread", text, reply, ...), or None."""
    at(p, c); cell = state(p).get("cell") or {}
    if cell.get("comment"): return ["thread", cell["comment"]["text"]] + [r["text"] for r in cell["comment"]["replies"]]
    return ["note", cell["note"]] if cell.get("note") else None


def targets(p): return state(p).get("targets") or {}


def click(p, name):
    t = wait(lambda: targets(p).get(name), 8)
    if not t: invalid(f"no {name} on screen: {sorted(targets(p))[:60]}")
    if not (0 <= t[0] < p.viewport_size["width"] and 0 <= t[1] < p.viewport_size["height"]): invalid(f"{name} is outside the window: {t}")
    p.bring_to_front(); p.mouse.move(*t); time.sleep(0.2); p.mouse.click(*t); time.sleep(0.7)


def edit_row(p):
    """The middle of Edit in the comment's menu ("Edit" is also in the menu bar, so it has no name of its own)."""
    rows = [r for r in (state(p).get("label_clashes") or {}).get("Edit", []) if r[1] > 100]
    return rows[0] if len(rows) == 1 else None


def menu_edit(p, dx=0):
    click(p, "comment:more"); t = wait(lambda: edit_row(p), 8)
    if not t: invalid("no Edit in the comment's menu")
    p.mouse.move(t[0] + dx, t[1]); time.sleep(0.3); p.mouse.click(t[0] + dx, t[1]); time.sleep(0.8)


def key(p, k): p.bring_to_front(); p.keyboard.press(k); time.sleep(0.7)


def typing(p, text): p.bring_to_front(); p.keyboard.type(text, delay=30); time.sleep(0.5)


def away(p): p.bring_to_front(); p.mouse.click(700, 620); time.sleep(0.8)


def delete_note(p, c, meanwhile=None):
    """Right-click on the cell, Delete note; `meanwhile` runs while the menu is open."""
    at(p, c); xy = state(p).get("activeXY"); p.bring_to_front(); p.mouse.click(*xy, button="right"); time.sleep(0.8)
    row = lambda: [v for k, v in targets(p).items() if k.split(": ")[-1] == "Delete note"]  # noqa: E731
    t = wait(row, 8)
    if not t: invalid(f"no Delete note in the cell's menu: {sorted(targets(p))[:80]}")
    if meanwhile: meanwhile()
    if not wait(row, 2): invalid("the menu closed by itself")
    p.bring_to_front(); p.mouse.move(*row()[0][:2]); time.sleep(0.2); p.mouse.click(*row()[0][:2]); time.sleep(0.8)


def comment_box(p, c, text):
    at(p, c); key(p, "Control+Alt+m"); typing(p, text)
    if not wait(lambda: "Comment" in targets(p), 8): invalid("the comment can't be sent")


def note_box(p, c, text=""):
    at(p, c); key(p, "Shift+F2")
    if text: typing(p, text)


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="dark" if DARK else "light", viewport={"width": 1200, "height": 1000})
            c.add_init_script(_store_js(DARK)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        fid = ca.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c580'))}&folder=&token=r{secrets.token_hex(5)}").json()["id"]

        def access(people):
            r = ca.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": people}))
            if not r.ok: invalid(f"share {r.status}")
        access({"bob": "edit"})

        def openp(c):
            p = c.new_page(); s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and p.evaluate("window.__welcomes") > 0, 90): invalid("no live connection")
            p.mouse.click(700, 620); time.sleep(0.5); return p
        pa, pb = openp(ca), openp(cb)

        def shot(p, n): p.bring_to_front(); time.sleep(0.4); p.screenshot(path=os.path.join(s.shots, f"{b}-{'dark' if DARK else 'light'}-{n}.png"))

        def in_file(*texts):
            """Every one of `texts` stands in a comment part of the downloaded file."""
            r = ca.request.get(s.base + f"/api/files/{fid}")
            if not r.ok: invalid(f"download {r.status}")
            z = zipfile.ZipFile(io.BytesIO(r.body()))
            parts = "".join(z.read(n).decode() for n in z.namelist() if re.search("omments", n))
            return all(t in parts for t in texts)

        def same(what, c, want, *file):
            got = {}

            def eq(): got.update(ada=words(pa, c), ben=words(pb, c)); return got["ada"] == got["ben"] == want
            check(wait(eq), f"{b} {what}: both screens", (got, want))
            if file: check(wait(lambda: in_file(*file), 30), f"{b} {what}: in the .xlsx", file)

        def both(c, want):
            if not wait(lambda: words(pa, c) == words(pb, c) == want): invalid(f"{c} is not {want} to begin with: {words(pa, c)} {words(pb, c)}")

        def said(p): return " ".join([str(state(p).get("message_bar") or ""), json.dumps(state(p).get("arrived") or {}, ensure_ascii=False)])

        # 1
        note_box(pa, "D3", "Total from the bank"); away(pa); both("D3", ["note", "Total from the bank"])
        comment_box(pb, "D3", "Is that before fees?"); shot(pb, "1-writing"); click(pb, "Comment")
        check("note" in said(pb), f"{b} 1: Ben is told what became of the note", said(pb)); shot(pb, "1-thread")
        same("1 a comment on a note", "D3", ["thread", "Total from the bank", "Is that before fees?"], "Total from the bank", "Is that before fees?")
        at(pb, "A20"); key(pb, "Control+z"); same("1 undone", "D3", ["note", "Total from the bank"], "Total from the bank")
        # 2
        note_box(pa, "D6", "Draft"); away(pa); both("D6", ["note", "Draft"])
        note_box(pb, "D6", " by Ben"); run(pa, "review.newNote", cell="D6", text="Final by Ada"); time.sleep(1.5); away(pb)
        check("Both texts" in said(pb), f"{b} 2: Ben is told", said(pb)); shot(pb, "2-both")
        got = words(pb, "D6") or ["", ""]
        check(got[1].startswith("Final by Ada\n\n") and "Draft" in got[1] and "by Ben" in got[1], f"{b} 2: both texts", got)
        same("2 a note changed meanwhile", "D6", got, "Final by Ada", "by Ben")
        note_box(pb, "D6"); run(pa, "review.newNote", cell="D6", text="Ada again"); time.sleep(1.5); away(pb)
        same("2 only looked at", "D6", ["note", "Ada again"])
        # 3
        comment_box(pb, "D9", "Ben first?"); pb.evaluate("window.__lagOut = 4000"); click(pb, "Comment")
        comment_box(pa, "D9", "Ada first?"); click(pa, "Comment"); time.sleep(5); pb.evaluate("window.__lagOut = 0")
        same("3 two first comments", "D9", ["thread", "Ada first?", "Ben first?"], "Ada first?", "Ben first?")
        note_box(pb, "D11", "Ben's note"); pb.evaluate("window.__lagOut = 4000"); away(pb)
        note_box(pa, "D11", "Ada's note"); away(pa); time.sleep(5); pb.evaluate("window.__lagOut = 0")
        same("3 two first notes", "D11", ["note", "Ada's note\n\nBen's note"])
        comment_box(pb, "D13", "one"); click(pb, "Comment"); both("D13", ["thread", "one"]); at(pb, "D13")
        menu_edit(pb, -60); typing(pb, " by Ben"); pb.evaluate("window.__lagOut = 4000"); click(pb, "Save")
        run(pa, "review.newComment", cell="D13", text="changed by Ada"); time.sleep(5); pb.evaluate("window.__lagOut = 0")
        told = wait(lambda: "by Ben" in said(pb), 10)
        check(told, f"{b} 3: the refused edit's text is on screen", said(pb)); shot(pb, "3-refused")
        same("3 an edit of a changed comment", "D13", ["thread", "changed by Ada"])
        if told: click(pb, "arrived:close")
        # 4
        comment_box(pa, "D15", "Which month?"); click(pa, "Comment"); both("D15", ["thread", "Which month?"]); at(pb, "D15")
        click(pb, "comment:box"); typing(pb, "December")
        n = pb.evaluate("window.__welcomes"); pb.evaluate("window.__down = true; window.__live.close()"); time.sleep(3); pb.evaluate("window.__down = false")
        if not wait(lambda: pb.evaluate("window.__welcomes") > n, 90): invalid("Ben did not come back")
        time.sleep(1.5); shot(pb, "4-back"); click(pb, "comment:send")
        same("4 a reply over a lost connection", "D15", ["thread", "Which month?", "December"], "December")
        # 5
        comment_box(pb, "D17", "menu"); click(pb, "Comment"); at(pb, "D17"); click(pb, "comment:more")
        if not wait(lambda: edit_row(pb), 8): invalid("no Edit in the comment's menu")
        shot(pb, "5-menu"); key(pb, "Escape")
        check(not edit_row(pb) and "comment:more" in targets(pb), f"{b} 5: Escape closes the menu, the card stays", sorted(targets(pb))[:40])
        at(pb, "A20"); at(pb, "D17"); menu_edit(pb, 60)
        check("Save" in targets(pb), f"{b} 5: the right end of Edit opens the box", sorted(targets(pb))[:40]); key(pb, "Escape")
        # 6
        at(pb, "H2"); s_ = pb.evaluate("async () => await starsheets.wait(starsheets.run('panel:dropdown', {}))")
        if not wait(lambda: "dv:item:0" in targets(pb), 8): invalid(f"the panel is not open: {s_}")
        click(pb, "dv:item:0"); typing(pb, "Yes"); click(pb, "Done")
        items = lambda p: ((state(p).get("cell") or {}).get("validation") or {}).get("items")  # noqa: E731
        at(pa, "H2"); check(wait(lambda: items(pa) == ["Yes"], 10), f"{b} 6: a drop-down of one item", items(pa))
        # 8
        run(pa, "review.newNote", cell="B21", text="Ada's row"); both("B21", ["note", "Ada's row"])
        note_box(pb, "B22", "Ben's row"); run(pa, "home.insertRows", rows="21:21"); time.sleep(1.5); shot(pb, "8-row"); typing(pb, " and more"); away(pb)
        same("8 a row above an open note", "B23", ["note", "Ben's row and more"]); same("8 the neighbour", "B22", ["note", "Ada's row"])
        for c in ("B24", "B25"):
            run(pa, "review.newNote", cell=c, text="check"); run(pa, "review.newComment", cell=c, text="why?", author="Ada (ada)")
        both("B24", ["thread", "check", "why?"]); at(pb, "B24"); click(pb, "comment:box"); typing(pb, "a late reply")
        run(pa, "home.deleteRows", rows="24:24"); box = wait(lambda: state(pb).get("message"), 15) or {}
        check("a late reply" in box.get("text", ""), f"{b} 8: the thread went, Ben's reply is on screen", box); shot(pb, "8-gone"); key(pb, "Enter")
        same("8 the thread that took its place", "B24", ["thread", "check", "why?"])
        comment_box(pb, "D20", "delete me"); click(pb, "Comment"); both("D20", ["thread", "delete me"])
        pb.evaluate("window.__lagOut = 4000"); run(pb, "review.deleteComment", cell="D20")
        run(pa, "review.replyComment", cell="D20", text="wait", author="Ada (ada)"); time.sleep(5); pb.evaluate("window.__lagOut = 0")
        told = wait(lambda: "Someone changed this comment just now" in said(pb), 10)
        check(told, f"{b} 8: Ben is told why the comment is still there", said(pb)); shot(pb, "8-refused")
        if "arrived:close" in targets(pb): click(pb, "arrived:close")
        same("8 a delete against a reply", "D20", ["thread", "delete me", "wait"], "wait")
        # 9
        run(pa, "review.newNote", cell="B3", text="Ada's words", author="Ada Lee (ada)"); both("B3", ["note", "Ada's words"])
        note_box(pb, "B3", " and Ben's"); away(pb); comment_box(pb, "B3", "see above"); click(pb, "Comment"); time.sleep(1); at(pa, "B3"); time.sleep(1)
        c = (state(pa).get("cell") or {}).get("comment") or {}
        check(c.get("author") == "Note" and "Ben's" in c.get("text", ""), f"{b} 9: whose words", c); shot(pa, "9-whose")
        note_box(pb, "B6", "no connection"); n = pb.evaluate("window.__welcomes"); pb.evaluate("window.__down = true; window.__live.close()")
        run(pa, "home.insertRows", rows="5:5"); time.sleep(2); pb.evaluate("window.__down = false")
        if not wait(lambda: pb.evaluate("window.__welcomes") > n, 90): invalid("Ben did not come back")
        box = wait(lambda: state(pb).get("message"), 6) or {}
        if "no connection" in box.get("text", ""): check(True, f"{b} 9: moved while away: his words are on screen", box); key(pb, "Enter")
        else: away(pb); same("9 moved while away", "B7", ["note", "no connection"])
        run(pa, "home.deleteRows", rows="5:5"); time.sleep(1.5)
        p2 = openp(cb); at(pb, "D20"); click(pb, "comment:box"); typing(pb, "from tab one"); at(p2, "D20"); click(p2, "comment:box"); typing(p2, "from tab two")
        click(p2, "comment:send"); time.sleep(1.5); pb.bring_to_front(); click(pb, "comment:send")
        same("9 one person in two tabs", "D20", ["thread", "delete me", "wait", "from tab two", "from tab one"])
        # 11
        run(pa, "review.newNote", cell="F8", text="Ada's F"); both("F8", ["note", "Ada's F"]); at(pa, "A1"); run(pa, "home.insertRows", rows="7:7"); both("F9", ["note", "Ada's F"])
        note_box(pb, "F10", "while she undoes"); at(pa, "A1"); key(pa, "Control+z")
        if not wait(lambda: words(pa, "F8") == ["note", "Ada's F"]): invalid("Ada's Undo did not take the row out")
        box = wait(lambda: state(pb).get("message"), 8) or {}
        check("while she undoes" in box.get("text", ""), f"{b} 11: Ada undoes a row: Ben's words are on screen", box); shot(pb, "11-undone")
        if box: key(pb, "Enter")
        else: away(pb)
        same("11 the neighbour's cell", "F10", None); same("11 Ada's note", "F8", ["note", "Ada's F"])
        # 12
        line = "Someone changed this note just now. Delete it again if you still want to."
        for c, cmd, new, want in (("E12", "review.newNote", {"text": "Ada's new words", "was": "old"}, ["note", "Ada's new words"]),
                                  ("E14", "review.newComment", {"text": "Ada asks", "author": "Ada (ada)", "new": True}, ["thread", "old", "Ada asks"])):
            run(pa, "review.newNote", cell=c, text="old"); both(c, ["note", "old"])

            def ada():
                run(pa, cmd, cell=c, **new)
                if not wait(lambda: want[-1] in json.dumps(state(pb).get("cell") or {}), 10): invalid("Ada's words did not reach Ben")
            if want[0] == "note": delete_note(pb, c, ada)
            else:  # the open menu would drop Delete note for a comment, so the two cross on the way
                pb.evaluate("window.__lagOut = 4000"); delete_note(pb, c); run(pa, cmd, cell=c, **new); time.sleep(5); pb.evaluate("window.__lagOut = 0")
            check(wait(lambda: line in said(pb), 8), f"{b} 12: {cmd} meanwhile: Ben is told", said(pb)); shot(pb, f"12-{c}")
            same(f"12 {cmd} meanwhile", c, want, want[-1])
            if want[0] == "note": delete_note(pb, c)
            else: at(pb, c); run(pb, "review.deleteComment")
            same(f"12 {cmd}: a second Delete", c, None)
        run(pa, "review.newNote", cell="E16", text="old"); both("E16", ["note", "old"])
        n = pb.evaluate("window.__welcomes"); pb.evaluate("window.__down = true; window.__live.close()"); time.sleep(1); delete_note(pb, "E16")
        check(words(pb, "E16") is None, f"{b} 12: without a connection it goes on Ben's screen", words(pb, "E16"))
        run(pa, "review.newNote", cell="E16", text="while he was away", was="old"); time.sleep(1); at(pb, "E16"); pb.evaluate("window.__down = false")
        if not wait(lambda: pb.evaluate("window.__welcomes") > n, 90): invalid("Ben did not come back")
        check(wait(lambda: line in said(pb), 10), f"{b} 12: deleted without a connection: Ben is told", said(pb)); shot(pb, "12-away")
        same("12 deleted without a connection", "E16", ["note", "while he was away"], "while he was away")
        cells = ("G12", "G13", "G14")
        for c in cells: run(pa, "review.newNote", cell=c, text="n " + c)
        both("G14", ["note", "n G14"]); pb.evaluate("window.__lagOut = 4000"); run(pb, "edit.clearAll", range="G12:G14")
        run(pa, "review.newNote", cell="G13", text="changed", was="n G13"); time.sleep(5); pb.evaluate("window.__lagOut = 0")
        check(wait(lambda: "1 note stayed" in said(pb), 10), f"{b} 12: several at once: Ben is told", said(pb)); shot(pb, "12-several")
        for c, want in zip(cells, (None, ["note", "changed"], None)): same("12 several at once " + c, c, want)
        at(pb, "A20"); key(pb, "Control+z")
        for c, want in zip(cells, ("n G12", "changed", "n G14")): same("12 undone " + c, c, ["note", want], want)
        # 10
        asked = []
        p2.on("dialog", lambda d: (asked.append(d.type), d.dismiss()))
        note_box(p2, "F3", "typed in an old page"); p2.evaluate("window.__old = true; window.__live.close()")
        check(wait(lambda: p2.wait_for_timeout(200) or "beforeunload" in asked, 30), f"{b} 10: an old page is told to load again; the browser asks first", asked)
        check(state(p2).get("fileId") == fid, f"{b} 10: it stays when the person says so"); shot(p2, "10-old"); time.sleep(8)
        check(words(pa, "F3") is None, f"{b} 10: nothing of it came in by itself", words(pa, "F3")); away(p2)
        check((words(p2, "F3") or ["", ""])[1] == "typed in an old page", f"{b} 10: what was typed is still in that page", words(p2, "F3"))
        same("10 the others' threads are as they were", "D20", ["thread", "delete me", "wait", "from tab two", "from tab one"])
        p2.close()
        # 7
        comment_box(pb, "D19", "My last words here"); pb.evaluate("window.__lagOut = 600000"); click(pb, "Comment")
        access({"bob": "remove"}); pb.bring_to_front(); box = wait(lambda: state(pb).get("message"), 20) or {}
        shot(pb, "7-no-access")
        check("My last words here" in box.get("text", ""), f"{b} 7: the message after losing access has Ben's words", box)
        # The check itself sees missing words.
        check(not in_file("never written"), f"{b} control: words that aren't in the file are noticed")


main()
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
