#!/usr/bin/env python3
"""Card 401 S2a: two people in one spreadsheet type, paste and undo with the real keyboard, and one of them loses the
connection for a while. After each part both screens and the file hold the same cells: everything both did, except what
was undone or refused (and said so). Real network and clipboard; one side's connection can be made slow on purpose.
Known until slice S2b, so not done here: a paste made WHILE offline goes over what others did meanwhile.
Part 7 cuts the connection when everything is answered; part 8 cuts it while a change is on its way, before and after the
server got it. KNOWN lines (slice S2b mends them, they don't fail the run): a change whose answer was lost runs again, a
Ctrl+Z that never arrived is not asked for again.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card401-two-people-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (no live connection, nothing copied, no refusal provoked)."""
import io, json, os, re, secrets, sys, time, zipfile
import xml.etree.ElementTree as ET
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
FAILS = []
# __lagOut, __lagIn: ms added to every message to / from the server, in order; __cut drops what is still held, as a lost connection does. __down: no new connection gets through. Notes what goes over.
SHIM = r"""(() => { const W = window.WebSocket, P = W.prototype, send = P.send, od = Object.getOwnPropertyDescriptor(P, 'onmessage');
 window.__lagOut = window.__lagIn = 0; window.__down = false; window.__log = []; window.__live = null; window.__copied = window.__pasted = null; window.__lost = 0;
 const sd = DataTransfer.prototype.setData; DataTransfer.prototype.setData = function (t, d) { if (t === 'text/plain') { if (window.__ev && window.__ev.eventPhase) window.__copied = d; else window.__lost++; } return sd.call(this, t, d); };
 window.addEventListener('copy', e => { window.__ev = e; }, true);
 window.addEventListener('paste', e => { window.__pasted = e.clipboardData.getData('text/plain'); }, true); let outAt = 0, inAt = 0;
 window.__cut = () => { const l = window.__live; l.__gone = true; window.__lagOut = window.__lagIn = outAt = inAt = 0; l.close(); };
 window.WebSocket = new Proxy(W, { construct(t, a) { return window.__down ? new t('ws://127.0.0.1:9/') : new t(...a); } });
 const note = (way, d) => { let o = {way, n: performance.now()}; try { const j = JSON.parse(d), c = j.c || {}; o.t = j.t; o.cseq = c.cseq; o.why = c.why; } catch (e) { o.t = 'packed'; }
   if (!['presence', 'people', 'check', 'saved'].includes(o.t)) window.__log.push(o); };
 P.send = function (d) { if (typeof d === 'string' && d.includes('"hello"')) window.__live = this; note('sent', d);
   const at = Math.max(outAt, performance.now() + window.__lagOut), w = at - performance.now(); outAt = at;
   if (w <= 0) return send.call(this, d); setTimeout(() => { if (this.__gone) return; try { send.call(this, d); } catch (e) {} }, w); };
 Object.defineProperty(P, 'onmessage', { configurable: true, get() { return this.__f; }, set(f) { this.__f = f;
   od.set.call(this, f && (e => { const at = Math.max(inAt, performance.now() + window.__lagIn), w = at - performance.now(); inAt = at;
     const go = () => { if (this.__f && !this.__gone) { note('got', e.data); this.__f.call(this, e); } }; w <= 0 ? go() : setTimeout(go, w); })); } }); })();"""


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:700], flush=True)
    if not ok: FAILS.append(what)
    return ok


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.2)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def run(p, name, **params):
    r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
    if "err" in r: invalid(f"command {name}: {r}")


def at(p, c): run(p, "selection.set", range=c)


def cells(p):
    at(p, "A1:Z60")
    st = state(p)
    return {a: t for a, t in (st.get("cells") or st.get("selection_cells") or []) if t}


def in_file(ctx, base, fid):
    r = ctx.request.get(base + f"/api/files/{fid}")
    if not r.ok: invalid(f"download {r.status}")
    z = zipfile.ZipFile(io.BytesIO(r.body())); ns = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
    ss = ["".join(t.text or "" for t in si.iter(ns + "t")) for si in ET.fromstring(z.read("xl/sharedStrings.xml"))] if "xl/sharedStrings.xml" in z.namelist() else []
    sheet = next(n for n in z.namelist() if re.match(r"xl/worksheets/sheet\d+\.xml$", n)); out = {}
    for c in ET.fromstring(z.read(sheet)).iter(ns + "c"):
        v = c.find(ns + "v")
        if v is not None: out[c.get("r")] = ss[int(v.text)] if c.get("t") == "s" else v.text
    return out


def drawn(p):
    # Firefox can take keys of one drawn frame in the wrong order (another fault, see card 419's check): one frame per value.
    p.evaluate("() => new Promise(r => { setTimeout(r, 2000); requestAnimationFrame(() => requestAnimationFrame(r)); })")


def key(p, k): p.bring_to_front(); p.keyboard.press(k); drawn(p)


def type_in(p, c, text): at(p, c); p.bring_to_front(); p.keyboard.type(text); key(p, "Enter")


def heard(p, t): return p.evaluate(f"window.__log.filter(m => m.way == 'got' && m.t == {json.dumps(t)}).length")


def lag(p, ms): p.evaluate(f"window.__lagOut = window.__lagIn = {ms}")


def quiet(p):
    if not wait(lambda: p.evaluate("performance.now() - Math.max(0, ...window.__log.map(m => m.n)) > 1000 + window.__lagOut + window.__lagIn"), 25):
        invalid("the connection never got quiet")


def sent(p, t): return p.evaluate(f"window.__log.filter(m => m.way == 'sent' && m.t == {json.dumps(t)}).length")


def lines(x): return (x or "").replace("\r\n", "\n").strip().split("\n")


def on_clipboard(p, text):
    """`text` is what the next paste gets. Both people share one clipboard; only Chromium lets a script read it, in Firefox
    the sign is that the page put it into the copy it last made."""
    p.bring_to_front()
    if "Chrome" in p.evaluate("navigator.userAgent"): return lines(p.evaluate("navigator.clipboard.readText()")) == text
    return lines(p.evaluate("window.__copied")) == text


def copy(p, cells_, *text):
    """Ctrl+C until it is on the clipboard. Since card 430 the page sometimes writes it a frame or two after the browser's
    copy event is over: the browser then drops it, and the old clipboard stays. Pressed again, and said (KNOWN)."""
    for _ in range(8):
        at(p, cells_); p.evaluate("window.__copied = null; window.__lost = 0"); key(p, "Control+c")
        if wait(lambda: lines(p.evaluate("window.__copied")) == list(text) and on_clipboard(p, list(text)), 5): return
        lost = p.evaluate("window.__lost")
        print(f"{'KNOWN (copy)' if lost else 'NOTE'} Ctrl+C on {cells_} did not reach the clipboard (written too late: {lost})", flush=True)
    invalid(f"the copy of {cells_} never reached the clipboard: {p.evaluate('window.__copied')!r}")


def paste(p, c, *text):
    if not wait(lambda: on_clipboard(p, list(text)), 15): invalid(f"{text} is not on the clipboard before the paste on {c}")
    at(p, c); p.evaluate("window.__pasted = null"); key(p, "Control+v")
    if not wait(lambda: p.evaluate("window.__pasted !== null"), 15): invalid(f"the browser sent no paste on {c}")
    if lines(p.evaluate("window.__pasted")) != list(text): invalid(f"the browser pasted {p.evaluate('window.__pasted')!r} on {c}")


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1200, "height": 800})
            if b == "chromium": c.grant_permissions(["clipboard-read", "clipboard-write"], origin=s.base)
            c.add_init_script(_store_js(False)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        own, ca, cb = ctx("ada", "adapassword"), ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        r = own.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c401'))}&folder=&token=r{secrets.token_hex(5)}")
        fid = r.json()["id"]
        r = own.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
        if not r.ok: invalid(f"share {r.status}")

        def openp(c):
            p = c.new_page(); s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and heard(p, "welcome") > 0, 90): invalid("no live connection")
            p.mouse.click(600, 500); time.sleep(0.5); return p
        pa, pb = openp(ca), openp(cb)
        want = {}

        def same(what):
            got = {}

            def eq():
                got.update(ada=cells(pa), ben=cells(pb), file=in_file(own, s.base, fid)); return got["ada"] == got["ben"] == got["file"] == want
            ok = wait(eq, 30)
            if ok: time.sleep(5); ok = eq()  # and it stays so
            check(ok, f"{b} {what}: both screens and the file hold the same {len(want)} cells", "" if ok else {w: sorted(set(want.items()) ^ set(g.items()))[:10] for w, g in got.items()})

        def corner(p): p.bring_to_front(); return p.screenshot(clip={"x": 1040, "y": 694, "width": 8, "height": 6})

        def box(p, n):
            """The refusal box is on screen: an empty corner of the sheet is dimmed until it is closed (and a picture)."""
            if not wait(lambda: heard(p, "rejected") > n, 20): invalid("no refusal was provoked")
            time.sleep(0.6); shot(p, f"box{n}"); dim = corner(p); p.keyboard.press("Escape"); time.sleep(0.8)
            clear = corner(p); check(dim != clear and clear == corner(p), f"{b} box {n}: it was on screen, Escape closed it")

        def shot(p, n): p.bring_to_front(); p.screenshot(path=os.path.join(s.shots, f"{b}-{n}.png"))

        # 1. Both type at the same time.
        for i in range(1, 9):
            for p, col, who in ((pa, "A", "ada"), (pb, "B", "ben")):
                type_in(p, f"{col}{i}", f"{who}{i}"); want[f"{col}{i}"] = f"{who}{i}"
        same("1 typing")

        # 2. Ada pastes once Ben's work is in; Ben goes on typing. Then she undoes the paste, and does it again (Ctrl+Y).
        quiet(pa); copy(pa, "A1:A2", "ada1", "ada2"); paste(pa, "D4", "ada1", "ada2")
        if not wait(lambda: cells(pb).get("D5") == "ada2", 15): invalid(f"the paste did nothing (copying broken?) {cells(pa)}")
        type_in(pb, "B10", "ben10"); want.update(D4="ada1", D5="ada2", B10="ben10")
        same("2 a paste")
        quiet(pa); key(pa, "Control+z"); type_in(pb, "B11", "ben11"); want["B11"] = "ben11"; del want["D4"], want["D5"]
        same("2 the paste undone, Ben's typing kept")
        quiet(pa); key(pa, "Control+y"); want.update(D4="ada1", D5="ada2")
        same("2 the paste done again")
        type_in(pb, "C1", "ben typo"); quiet(pb); key(pb, "Control+z")
        same("2 Ben undoes his own typing, not Ada's paste")

        # 3. A late paste is refused: Ben's work stays, what she typed next in an empty cell too; then it works.
        copy(pa, "A1:A2", "ada1", "ada2"); lag(pa, 1500)
        n = heard(pa, "rejected"); type_in(pb, "E5", "ben-e5"); paste(pa, "F4", "ada1", "ada2"); type_in(pa, "H1", "ada-h1")
        box(pa, n); lag(pa, 0); quiet(pa); want.update(E5="ben-e5", H1="ada-h1")
        same("3 a late paste refused, typing kept")
        paste(pa, "F4", "ada1", "ada2"); want.update(F4="ada1", F5="ada2")
        same("3 the paste done again")

        # 4. A late paste and Ctrl+Z before she hears of the refusal: her step before it is not undone.
        quiet(pa); lag(pa, 1500)
        n = heard(pa, "rejected"); type_in(pb, "E6", "ben-e6"); paste(pa, "J4", "ada1", "ada2"); key(pa, "Control+z")
        box(pa, n); lag(pa, 0); quiet(pa); want["E6"] = "ben-e6"
        same("4 undo after a refused paste")

        # 5. A late paste, a row put in, and a cell still being typed in: all of it goes, and nothing lands elsewhere.
        quiet(pa); lag(pa, 1500)
        n = heard(pa, "rejected"); type_in(pb, "E7", "ben-e7"); paste(pa, "J4", "ada1", "ada2"); run(pa, "home.insertRows", rows="3:3")
        at(pa, "K9"); pa.bring_to_front(); pa.keyboard.type("half typed"); drawn(pa)
        box(pa, n); key(pa, "Enter"); key(pa, "Escape")  # Enter would put in what was left open; on a closed cell it opens it
        lag(pa, 0); quiet(pa); want["E7"] = "ben-e7"
        same("5 a row and an open cell after a refused paste")

        # 6. Ada is offline for a while: both go on typing, Ben pastes, puts a value where nobody else is, and undoes one.
        w = heard(pa, "welcome"); pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1)
        for i in range(1, 6):
            type_in(pa, f"L{i}", f"off{i}"); type_in(pb, f"M{i}", f"on{i}"); want.update({f"L{i}": f"off{i}", f"M{i}": f"on{i}"})
        copy(pb, "B1:B2", "ben1", "ben2"); paste(pb, "N4", "ben1", "ben2"); want.update(N4="ben1", N5="ben2")
        type_in(pb, "N9", "gone"); quiet(pb); key(pb, "Control+z")
        time.sleep(1); mine, his = cells(pa), cells(pb)
        if "M1" in mine or "L1" in his or heard(pa, "welcome") > w: invalid(f"Ada was not offline {mine} {his}")
        check(mine.get("L5") == "off5", f"{b} 6: Ada sees her own typing while offline", mine); shot(pa, "offline")
        pa.evaluate("window.__down = false")
        if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
        same("6 back from offline")
        quiet(pa); key(pa, "Control+z"); del want["L5"]
        same("6 undo after coming back takes her last value only")

        # 7. The connection is cut in the middle of quick typing on both sides, three times.
        for k in range(3):
            w = heard(pa, "welcome")
            for i in range(1, 9):
                if i == 4: quiet(pa); pa.evaluate("window.__live.close()")
                for p, col, who in ((pa, "P", "a"), (pb, "Q", "b")):
                    c = f"{col}{k * 8 + i}"; type_in(p, c, f"{who}{k}x{i}"); want[c] = f"{who}{k}x{i}"
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
        same("7 cut while typing")

        # 8. Cut while something of Ada's is on its way. `before`: the server never got it; `after`: it did, she did not
        # hear so. A row put in and Ben's own value on top of hers show whether anything ran twice.
        def settles(what, right, known):
            """Both screens and the file come to `right`; or to it with some of `known` ({words: change}), which is said."""
            ways = [(right, "")]
            for words, change in known.items(): ways += [(change(dict(w)), (said + "; " if said else "") + words) for w, said in ways]
            got = {}

            def look():
                got.update(ada=cells(pa), ben=cells(pb), file=in_file(own, s.base, fid))
                return next((w for w in ways if got["ada"] == got["ben"] == got["file"] == w[0]), None)
            time.sleep(3); first = wait(look, 30); time.sleep(5); way = look()
            if way and first and way[0] == first[0] and way[1]: print(f"KNOWN (S2b) {b} {what}: {way[1]}", flush=True); shot(pa, "known-" + what.split(":")[0].replace(" ", "-"))
            else: check(way and first and way[0] == first[0], f"{b} {what}: there exactly once", {w: sorted(set(right.items()) ^ set(g.items()))[:10] for w, g in got.items()})
            want.clear(); want.update(way[0] if way else got["file"])

        def cut_and_back():
            w = heard(pa, "welcome"); pa.evaluate("window.__cut()")
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")

        def with_(d, gone=(), **new):
            for c in gone: d.pop(c, None)
            d.update(new); return d

        type_in(pb, "A50", "marker"); want["A50"] = "marker"; same("8 before")
        for when, held, row, low in (("before", "Out", 1, 50), ("after", "In", 2, 51)):
            quiet(pa); quiet(pb); n = sent(pa, "change")
            pa.evaluate(f"window.__lag{held} = 600000")
            type_in(pa, f"T{row}", f"ada {when}"); run(pa, "home.insertRows", rows="40:40")
            if not wait(lambda: sent(pa, "change") == n + 2, 5): invalid(f"not two changes on their way {sent(pa, 'change') - n}")
            want.pop(f"A{low}"); want[f"A{low + 1}"] = "marker"
            if when == "after":
                if not wait(lambda: cells(pb) == {**want, "T2": "ada after"}, 20): invalid(f"the server did not get it {cells(pb)}")
                type_in(pb, "T2", "ben over"); want["T2"] = "ben over"; time.sleep(1)
                if cells(pa).get("T2") != "ada after": invalid("Ada heard of it")
                known = {"the row is there twice": lambda d: with_(d, ("A52",), A53="marker"),
                         "her value was put over Ben's newer one": lambda d: with_(d, T2="ada after")}
            else:
                type_in(pb, "V1", "ben meanwhile"); want.update(T1="ada before", V1="ben meanwhile"); time.sleep(1)
                if "T1" in cells(pb): invalid("the server got it")
                known = {}
            cut_and_back(); settles(f"8 typing and a row, cut {when} the server got them", dict(want), known)
        for when, held, row in (("before", "Out", 1), ("after", "In", 2)):
            type_in(pa, f"X{row}", f"stays {when}"); type_in(pa, f"Y{row}", f"undone {when}")
            want.update({f"X{row}": f"stays {when}", f"Y{row}": f"undone {when}"}); same(f"8 undo, {when}")
            quiet(pa); n = sent(pa, "undo"); pa.evaluate(f"window.__lag{held} = 600000"); key(pa, "Control+z")
            if not wait(lambda: sent(pa, "undo") == n + 1, 5): invalid("no undo on its way")
            undone = f"Y{row}"
            if when == "after" and not wait(lambda: undone not in cells(pb), 20): invalid("the server did not get the undo")
            if when == "before" and undone not in cells(pb): invalid("the server got the undo")
            text = want.pop(undone)
            known = {} if when == "after" else {"the undo was not done, without a word": lambda d: with_(d, **{undone: text})}
            cut_and_back(); settles(f"8 undo, cut {when} the server got it", dict(want), known)
        type_in(pa, "Z2", "ada last"); type_in(pb, "Z3", "ben last"); want.update(Z2="ada last", Z3="ben last"); same("8 after it all")
        ok = wait(lambda: state(pa).get("saveStatus", "").startswith("Saved") and state(pb).get("saveStatus", "").startswith("Saved"), 20)
        check(ok, f"{b}: the title row says Saved on both screens", [state(p).get("saveStatus") for p in (pa, pb)])
        shot(pa, "end")
        # The check itself sees a missing value.
        run(pa, "cell.set", cell="Z1", input="not expected"); check(cells(pa) != want, "control: a difference is noticed")


main()
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
