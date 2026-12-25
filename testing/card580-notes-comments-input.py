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
            c = s.browser.new_context(color_scheme="dark" if DARK else "light", viewport={"width": 1200, "height": 800})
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
