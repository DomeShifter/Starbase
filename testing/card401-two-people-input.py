#!/usr/bin/env python3
"""Card 401 S2a: two people in one spreadsheet type, paste and undo with the real keyboard, and one of them loses the
connection for a while. After each part both screens and the file hold the same cells: everything both did, except what
was undone or refused (and said so). Real network and clipboard; one side's connection can be made slow on purpose.
Part 6 also pastes WHILE offline over what the other one typed meanwhile: that is refused and said; an undo pressed offline
takes back only what never went out.
Part 7 cuts the connection when everything is answered: nothing typed is missing, and nobody is told to look where they are, as
Ben only types; 7b does the same with a cell of Ada's open, and with a row put in above her. Part 8 cuts it while a change is on its way, before and after the
server got it, a Ctrl+Z included.
Parts 9 and 10 (argument `outside`) need someone beside the test server: the check prints "OUTSIDE <n> <what>", and goes on
when the file outside-<n> is there in the folder it runs in:
  restart    the test server is restarted as a release does it (docker restart -t 10)
  readonly   no spreadsheet can be saved any more (its folder for earlier versions can't be written in); `writable`: it can again
  old        the server and the web app of the release before this one (their connection speaks another protocol); `new`: ours
Part 9, for an .xlsx and for a .csv (which can't hold what the server remembers): an answer lost and a restart before the tab
is back; a restart while both type; a save that fails, seen again after loading the page again. Part 10: a release while old tabs are open.
Part 11: pastes made where no other tab helps: offline until the file was closed on the server; a second one before the
first was answered; right after opening, alone and with Ben there, who adds a comment; as the first thing in a new spreadsheet.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card401-two-people-input.py [outside] [from=9|from=10|from=11|from=12]  (12: part 11 from Ben's comment on)
Exit 1 on any FAIL, 3 when the test itself is broken (no live connection, nothing copied, no refusal provoked)."""
import csv, io, json, os, re, secrets, sys, time, zipfile
import xml.etree.ElementTree as ET
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
FAILS = []
BY_WORKS = []  # part 9, per file: how often the server said that saving works while there was more to save
COPIED = []  # what `copy` last saw on the clipboard
SLOW = 4000  # ms: longer than it takes to paste after the other person typed, on a busy machine too (1500 was not)
OUTSIDE = "outside" in sys.argv[1:]
FROM = int(next((a[5:] for a in sys.argv[1:] if a.startswith("from=")), 1))
# __lagOut, __lagIn: ms added to every message to / from the server, in order; __cut drops what is still held, as a lost connection does. __down: no new connection gets through. Notes what goes over.
SHIM = r"""(() => { const W = window.WebSocket, P = W.prototype, send = P.send, od = Object.getOwnPropertyDescriptor(P, 'onmessage');
 window.__lagOut = window.__lagIn = 0; window.__down = false; window.__log = []; window.__live = null; window.__copied = window.__pasted = null; window.__lost = 0;
 const sd = DataTransfer.prototype.setData; DataTransfer.prototype.setData = function (t, d) { if (t === 'text/plain') { if (window.__ev && window.__ev.eventPhase) window.__copied = d; else window.__lost++; } return sd.call(this, t, d); };
 window.addEventListener('copy', e => { window.__ev = e; }, true);
 window.addEventListener('paste', e => { window.__pasted = e.clipboardData.getData('text/plain'); }, true); let outAt = 0, inAt = 0;
 window.__cut = () => { const l = window.__live; l.__gone = true; window.__lagOut = window.__lagIn = outAt = inAt = 0; l.close(); };
 window.WebSocket = new Proxy(W, { construct(t, a) { return window.__down ? new t('ws://127.0.0.1:9/') : new t(...a); } });
 const note = (way, d) => { let o = {way, n: performance.now()}; try { const j = JSON.parse(d), c = j.c || {}; o.t = j.t; o.cseq = c.cseq; o.why = c.why; o.seq = c.seq; } catch (e) { o.t = 'packed'; }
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


def run(p, name, /, **params):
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
    if not r.body().startswith(b"PK"):
        rows = csv.reader(io.StringIO(r.body().decode("utf-8-sig")))
        return {f"{chr(65 + x)}{y}": v for y, row in enumerate(rows, 1) for x, v in enumerate(row) if v}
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
    return (lines(p.evaluate("window.__copied")) if p.evaluate("window.__copied") else COPIED) == text  # a page just opened copied nothing itself


def copy(p, cells_, *text):
    """Ctrl+C until it is on the clipboard. Since card 430 the page sometimes writes it a frame or two after the browser's
    copy event is over: the browser then drops it, and the old clipboard stays. Pressed again, and said (KNOWN)."""
    for _ in range(8):
        at(p, cells_); p.evaluate("window.__copied = null; window.__lost = 0"); key(p, "Control+c")
        if wait(lambda: lines(p.evaluate("window.__copied")) == list(text) and on_clipboard(p, list(text)), 5): COPIED[:] = text; return
        lost = p.evaluate("window.__lost")
        print(f"{'KNOWN (copy)' if lost else 'NOTE'} Ctrl+C on {cells_} did not reach the clipboard (written too late: {lost})", flush=True)
    invalid(f"the copy of {cells_} never reached the clipboard: {p.evaluate('window.__copied')!r}")


def paste(p, c, *text):
    if not wait(lambda: on_clipboard(p, list(text)), 15): invalid(f"{text} is not on the clipboard before the paste on {c}")
    at(p, c); p.evaluate("window.__pasted = null"); key(p, "Control+v")
    if not wait(lambda: p.evaluate("window.__pasted !== null"), 15): invalid(f"the browser sent no paste on {c}")
    if lines(p.evaluate("window.__pasted")) != list(text): invalid(f"the browser pasted {p.evaluate('window.__pasted')!r} on {c}")


def outside(what, _n=[0]):
    """Asks whoever stands beside the server for `what`; returns what waits until it is done."""
    _n[0] += 1; done = f"outside-{_n[0]}"
    print(f"OUTSIDE {_n[0]} {what}", flush=True)
    return lambda: wait(lambda: os.path.exists(done), 180) or invalid(f"nobody did: {what}")


def told(p):
    """What the bar says, the newest first as it shows them, as (title, foot, text); each is closed with its Close."""
    out = []
    for _ in range(40):
        st = state(p); m = st.get("arrived")
        if not m: return out
        to = (st.get("targets") or {}).get("arrived:close")
        if not to: invalid(f"a message without a Close on screen: {m}")
        p.bring_to_front(); p.mouse.click(*to); time.sleep(0.8)
        if (state(p).get("arrived") or {}).get("count", 0) != m["count"] - 1: invalid(f"Close did not close one message: {m}")
        out.append((m["title"], m.get("foot"), m["text"]))
    invalid("the messages don't end")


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
        want, name_of = {}, []

        def same(what):
            got = {}

            def eq():
                got.update(ada=cells(pa), ben=cells(pb), file=in_file(own, s.base, fid)); return got["ada"] == got["ben"] == got["file"] == want
            ok = wait(eq, 30)
            if ok: time.sleep(5); ok = eq()  # and it stays so
            check(ok, f"{b} {what}: both screens and the file hold the same {len(want)} cells", "" if ok else {w: sorted(set(want.items()) ^ set(g.items()))[:10] for w, g in got.items()})

        def corner(p): p.bring_to_front(); return p.screenshot(clip={"x": 1040, "y": 694, "width": 8, "height": 6})

        def bar(p): return state(p).get("arrived") or {}

        def read(p, name):
            """The messages in the bar (card 516), oldest first, each closed with its Close; the page behind is never dimmed, and
            closing one never closes two. A bar that is said to be there but isn't drawn, or won't close, is a FAIL."""
            texts = []; clear = None
            for _ in range(12):
                m = bar(p)
                if not m: break
                at_ = (state(p).get("targets") or {}).get("arrived:close"); dim = corner(p); texts.append(m["text"])
                if not check(at_, f"{b} {name}: the bar is on screen with a Close", m): break
                p.mouse.click(*at_); p.mouse.move(600, 300); time.sleep(0.8); left = bar(p).get("count", 0); clear = corner(p)
                if not check(left == m["count"] - 1 and dim == clear, f"{b} {name}: Close closed that one message, and nothing was dimmed", [m, left, dim == clear]): break
            return texts

        def box(p, n):
            """The refusal is on screen: in the bar, with its words, until its Close is clicked (and a picture)."""
            if not wait(lambda: heard(p, "rejected") > n, 20): invalid(f"no refusal was provoked; Ada's connection last: {p.evaluate('window.__log.slice(-8).map(m => [m.way, m.t, m.cseq, Math.round(m.n)])')}")
            time.sleep(0.6); shot(p, f"box{n}"); why = p.evaluate("window.__log.filter(m => m.way == 'got' && m.t == 'rejected').at(-1).why")
            told = read(p, f"box {n}"); check(why and any(why in t for t in told), f"{b} box {n}: the refusal and its reason were on screen", [why, told])

        def shot(p, n): p.bring_to_front(); p.screenshot(path=os.path.join(s.shots, f"{b}-{n}.png"))

        def settles(what, right, known):
            """Both screens and the file come to `right`; or to it with some of `known` ({words: change}), which is said."""
            ways = [(right, "")]
            for words, change in known.items(): ways += [(change(dict(w)), (said + "; " if said else "") + words) for w, said in ways]
            got = {}

            def look():
                got.update(ada=cells(pa), ben=cells(pb), file=in_file(own, s.base, fid))
                return next((w for w in ways if got["ada"] == got["ben"] == got["file"] == w[0]), None)
            time.sleep(3); first = wait(look, 30); time.sleep(5); way = look()
            if way and first and way[0] == first[0] and way[1]: print(f"KNOWN (S2b-2) {b} {what}: {way[1]}", flush=True); shot(pa, "known-" + what.split(":")[0].replace(" ", "-"))
            else: check(way and first and way[0] == first[0], f"{b} {what}: there exactly once", {w: sorted(set(right.items()) ^ set(g.items()))[:10] for w, g in got.items()})
            want.clear(); want.update(way[0] if way else got["file"])

        def cut_and_back():
            w = heard(pa, "welcome"); pa.evaluate("window.__cut()")
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")

        def openfile(kind):
            """A new file of this kind, shared with Ben, open in both tabs."""
            nonlocal fid, pa, pb
            for p in (pa, pb): p.close()
            name = s.unique("c401")
            if kind == "csv": r = own.request.post(s.base + f"/api/files?name={quote(name)}.csv&as_is=1&folder=", headers={"Content-Type": "application/octet-stream"}, data=b"")
            else: r = own.request.post(s.base + f"/api/new?kind=sheet&name={quote(name)}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {kind} {r.status} {r.text()[:200]}")
            fid = r.json()["id"]; name_of[:] = [name]
            r = own.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")
            pa, pb = openp(ca), openp(cb); want.clear()

        def a_box(p, name):
            """Whether something is said on screen, in the bar or (Saved as a copy, a tab of the old release) in a box, which dims
            an empty corner until it is closed; all of it is closed then."""
            time.sleep(1); shot(p, name); told = read(p, name); dim = corner(p); p.keyboard.press("Escape"); time.sleep(0.8); return bool(told) or dim != corner(p)

        def line(p): return state(p).get("saveStatus", "")

        def cut_restart_back(kind):
            """Ada's typing and her row are in the file, she did not hear so, and the server restarts before she is back."""
            type_in(pb, "A50", "marker"); want["A50"] = "marker"; same(f"9 {kind} before"); quiet(pa); quiet(pb)
            n = sent(pa, "change"); pa.evaluate("window.__lagIn = 600000")
            type_in(pa, "T2", "ada after"); run(pa, "home.insertRows", rows="40:40")
            if not wait(lambda: sent(pa, "change") == n + 2, 5): invalid(f"not two changes on their way {sent(pa, 'change') - n}")
            want.pop("A50"); want["A51"] = "marker"
            if not wait(lambda: cells(pb) == {**want, "T2": "ada after"}, 20): invalid(f"the server did not get it {cells(pb)}")
            type_in(pb, "T2", "ben over"); want["T2"] = "ben over"; quiet(pb)
            if cells(pa).get("T2") != "ada after": invalid("Ada heard of it")
            w, v = heard(pa, "welcome"), heard(pb, "welcome")
            pa.evaluate("window.__down = true; window.__cut()"); outside("restart")()
            if not wait(lambda: heard(pb, "welcome") > v, 90): invalid("Ben did not come back")
            pa.evaluate("window.__down = false")
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
            time.sleep(1); shot(pa, f"9-{kind}-back")
            told = a_box(pa, f"9-{kind}-box")
            if kind == "csv": check(told, f"{b} 9 csv: Ada is told that it can't be known whether her changes arrived")
            else: check(not told, f"{b} 9 xlsx: Ada is told nothing, the server knows")
            settles(f"9 {kind}, answer lost and a restart: Ada's row and Ben's newer value", dict(want), {})

        def restart_while_typing(kind):
            seen = [heard(p, "welcome") for p in (pa, pb)]; done = None
            for i in range(1, 16):
                if i == 4: done = outside("restart")
                for p, col, who in ((pa, "K", "a"), (pb, "M", "b")): type_in(p, f"{col}{i}", f"{who}{i}"); want[f"{col}{i}"] = f"{who}{i}"
                if i == 6: run(pb, "home.insertRows", rows="45:45"); want.pop("A51"); want["A52"] = "marker"
            done()
            if not wait(lambda: all(heard(p, "welcome") > w for p, w in zip((pa, pb), seen)), 90): invalid("the tabs did not both come back")
            boxes = [a_box(p, f"9-{kind}-typing-{who}") for p, who in ((pa, "ada"), (pb, "ben"))]
            check(not any(boxes), f"{b} 9 {kind}: a restart while both type, nobody is asked to check anything", boxes)
            same(f"9 {kind}, a restart while both type")

        def save_fails(kind):
            quiet(pb); outside("readonly")(); type_in(pb, "Z5", "not yet"); want["Z5"] = "not yet"
            if not wait(lambda: line(pa).startswith("Not saved: "), 40): return check(False, f"{b} 9 {kind}: the title row says why it isn't saved", line(pa))
            why = line(pa); print(f"NOTE {b} {kind}: {why!r}", flush=True)
            check(line(pb) == why, f"{b} 9 {kind}: both title rows say it isn't saved, and why", [line(pa), line(pb)])
            boxes = [a_box(p, f"9-{kind}-notsaved-{who}") for p, who in ((pa, "ada"), (pb, "ben"))]; check(all(boxes), f"{b} 9 {kind}: a box says it too", boxes)
            s.goto(f"/?file={fid}&test", page=pa)
            if not wait(lambda: state(pa).get("fileId") == fid and heard(pa, "welcome") > 0, 90): invalid("no live connection after loading the page again")
            time.sleep(1); shot(pa, f"9-{kind}-notsaved-again")
            check(line(pa) == why, f"{b} 9 {kind}: after loading the page again it still says so", line(pa))
            check(in_file(own, s.base, fid).get("Z5") is None, f"{b} 9 {kind}: control: it is not in the file yet")
            # Ben types before saving works again and goes on. His page also puts in a value every few ms, so that something is mostly
            # still to be saved when a save is done: then `save_works` takes the words away. A small file can be saved between two
            # values: then `saved` does. Which one it was is said; over the files of a run `save_works` must have come at least once.
            # The server saves 30 s after the first unsaved change then, but at least 10 s after the last failed try.
            pb.evaluate("() => { let n = 0; window.__busy = setInterval(() => starsheets.run('cell.set', {cell: 'Z7', input: `busy ${++n}`}), 15); }")
            works = heard(pa, "save_works"); done = outside("writable"); typing, start, last, gap = 0, time.time(), time.time(), 0
            while time.time() - start < 75 and line(pa).startswith("Not saved"):
                typing += 1; type_in(pb, "Z6", f"on {typing}"); want["Z6"] = f"on {typing}"; gap, last = max(gap, time.time() - last), time.time()
            seen, now = heard(pa, "save_works") - works, line(pa); pb.evaluate("clearInterval(window.__busy)"); type_in(pb, "Z7", "calm"); want["Z7"] = "calm"
            done(); print(f"NOTE {b} {kind}: typed {typing} values in {time.time() - start:.0f} s, longest gap {gap:.1f} s; `save_works` came {seen} times; it then said {now!r}", flush=True)
            BY_WORKS.append(seen); check(typing > 0 and not now.startswith("Not saved"), f"{b} 9 {kind}: 'Not saved' goes while Ben still types", [typing, seen, now]); shot(pa, f"9-{kind}-works-again")
            check(wait(lambda: line(pa) == line(pb) == "Saved", 40), f"{b} 9 {kind}: once it could be saved, both say Saved", [line(pa), line(pb)])
            same(f"9 {kind}, saved after all")

        def seq(p, t): return p.evaluate(f"Math.max(0, ...window.__log.filter(m => m.way == 'got' && m.t == {json.dumps(t)}).map(m => m.seq || 0))")

        def date_kept():
            """Whether B1 of the second sheet has its date format in the file."""
            r = own.request.get(s.base + f"/api/files/{fid}")
            if not r.ok: invalid(f"download {r.status}")
            z = zipfile.ZipFile(io.BytesIO(r.body())); ns = "{http://schemas.openxmlformats.org/spreadsheetml/2006/main}"
            sheets = sorted(n for n in z.namelist() if re.match(r"xl/worksheets/sheet\d+\.xml$", n)); st = ET.fromstring(z.read("xl/styles.xml"))
            if len(sheets) != 2: return False  # not saved yet
            c = next((c for c in ET.fromstring(z.read(sheets[1])).iter(ns + "c") if c.get("r") == "B1"), None)
            if c is None: return False
            n = st.find(ns + "cellXfs")[int(c.get("s", 0))].get("numFmtId"); codes = {f.get("numFmtId"): f.get("formatCode") for f in st.iter(ns + "numFmt")}
            return codes.get(n) == "yyyy-mm-dd"

        def alone(formats):
            """Ada, alone in the file, is offline until it was closed on the server, and pastes meanwhile. Back again she
            pastes something else before she hears about the first one."""
            nonlocal pb
            name = "with formats" if formats else "plain"; openfile("xlsx"); type_in(pa, "A1", "one"); want["A1"] = "one"
            if formats:
                run(pa, "home.insertSheet", name="Two"); run(pa, "cell.set", cell="B1", input="45000"); run(pa, "sheet.activate", sheet=0)
                run(pa, "home.wrapText", range="A1", on=False, clip=True); run(pa, "sheet.activate", sheet="Two")
                run(pa, "home.numberFormat", range="B1", code="yyyy-mm-dd"); run(pa, "sheet.activate", sheet=0); quiet(pa)
                if not wait(date_kept, 40): invalid("the date format never got into the file")
            else: same(f"11 {name}, before")
            pb.close(); copy(pa, "A1", "one"); quiet(pa); before = max(seq(pa, "applied"), seq(pa, "welcome")); w, n = heard(pa, "welcome"), heard(pa, "rejected")
            pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1); paste(pa, "D4", "one"); shot(pa, f"11-{name.split()[-1]}-offline"); time.sleep(25)
            if heard(pa, "welcome") > w: invalid("Ada was not offline")
            pa.evaluate(f"window.__lagIn = {2 * SLOW}; window.__down = false")
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
            if seq(pa, "welcome") < before + 5_000_000: invalid(f"the file was not closed meanwhile {before} {seq(pa, 'welcome')}")
            answers = lambda: heard(pa, "applied") + heard(pa, "rejected")
            a = answers(); paste(pa, "F4", "one")
            if answers() > a: invalid("the first paste was answered before the second was made")
            told = wait(lambda: heard(pa, "rejected") > n, 20)
            if told: box(pa, n)
            pa.evaluate("window.__lagIn = 0"); quiet(pa); pb = openp(cb); file = in_file(own, s.base, fid); shot(pa, f"11-{name.split()[-1]}-back")
            check(bool(told) != ("F4" in file), f"{b} 11 {name}: the second paste, made before the first was answered, is in the file or a box says it isn't", [bool(told), file])
            there = wait(lambda: in_file(own, s.base, fid).get("D4") == "one", 20)
            # Clip and a format after it: the file read again numbers its styles otherwise, so this paste may be refused, and said.
            check(there or (formats and told), f"{b} 11 {name}: the paste made offline is in the file" + (", or a box says it isn't" if formats else ""), [bool(told), in_file(own, s.base, fid)])
            print(f"NOTE {b} 11 {name}: the second paste was {'refused, in a box' if told else 'taken'}", flush=True)
            if formats: check(date_kept(), f"{b} 11 {name}: the date on the other sheet is still a date"); return
            paste(pa, "F4", "one"); want.update(D4="one", F4="one"); same(f"11 {name}, pasted again")

        def comments():
            """How many comments of Ben's the file holds."""
            r = own.request.get(s.base + f"/api/files/{fid}")
            if not r.ok: invalid(f"download {r.status}")
            z = zipfile.ZipFile(io.BytesIO(r.body())); return sum(z.read(n).count(b"Ben was here") > 0 for n in z.namelist() if "threadedComment" in n)

        def early(who):
            """Ada pastes right after opening the file, before the server hears of her (alone: before its first word reaches her).
            With Ben there he adds a comment in that gap: her paste was not made on the file as it is now, so it goes into a copy
            beside it, she is told so, and the file keeps what Ben did."""
            nonlocal pa, pb; ben = who != "alone"
            openfile("xlsx"); type_in(pb, "A1", "one"); want["A1"] = "one"; same(f"11 {who}, before"); copy(pa, "A1", "one"); pa.close()
            if who == "alone": pb.close(); time.sleep(25)
            pa = ca.new_page(); pa.add_init_script(f"window.__lagOut = {8 * SLOW}; {{ const t = setInterval(() => {{ if (window.__live) {{ window.__lagOut = 0; clearInterval(t); }} }}, 50); }}" if ben else f"window.__lagIn = {2 * SLOW};"); s.goto(f"/?file={fid}&test", page=pa)
            if not wait(lambda: state(pa).get("fileId") == fid and cells(pa).get("A1") == "one", 60): invalid("the file did not open")
            pa.bring_to_front(); pa.mouse.click(600, 500); paste(pa, "D4", "one")
            if heard(pa, "welcome"): invalid("she had joined before the paste")
            if ben:
                run(pb, "review.newComment", cell="C2", text="Ben was here", author="Ben (bob)")
                if not wait(lambda: comments() == 1, 40): invalid("control: Ben's comment never got into the file")
                if pa.evaluate(f"performance.now() - Math.min(...window.__log.filter(m => m.way == 'sent' && m.t == 'hello').map(m => m.n)) > {8 * SLOW - 500}"): invalid("the server heard of Ada before the comment was in")
            if not wait(lambda: heard(pa, "welcome"), 60): invalid("no live connection")
            pa.evaluate("window.__lagIn = 0"); time.sleep(2 * SLOW / 1000)
            if ben:
                check(wait(lambda: state(pa).get("fileId") not in (None, fid), 40), f"{b} 11 {who}: Ada goes on in a copy", state(pa).get("fileId"))
                there = state(pa).get("fileId"); told = wait(lambda: (m := state(pa).get("message")) and m["title"] == "Saved as a copy" and m, 10)
                check(told and "conflicted copy" in told["text"], f"{b} 11 {who}: and is told so", state(pa).get("message")); shot(pa, "11-early-copy")
                mine = {**want, "D4": "one"}
                check(wait(lambda: cells(pa) == in_file(own, s.base, there) == mine, 30), f"{b} 11 {who}: her early paste is in the copy", [cells(pa), in_file(own, s.base, there)])
                time.sleep(5); check(cells(pb) == in_file(own, s.base, fid) == want, f"{b} 11 {who}: the file itself is as Ben left it", [cells(pb), in_file(own, s.base, fid)])
                at(pb, "C2"); check(comments() == 1 and "Ben was here" in json.dumps(state(pb)), f"{b} 11 {who}: Ben's comment is still there, in the file and on his screen", comments()); return
            quiet(pa); pb = openp(cb); check(heard(pa, "rejected") == 0, f"{b} 11 {who}: a paste right after opening is not refused")
            want["D4"] = "one"; same(f"11 {who}, a paste right after opening")

        def brand_new():
            """The first thing done in a new spreadsheet is a paste; then Ctrl+Z and Ctrl+Y."""
            nonlocal fid, pa
            copy(pb, "A1", "one"); pa.close()
            r = own.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c401'))}&folder=&token=r{secrets.token_hex(5)}")  # as the New window does
            if not r.ok: invalid(f"new {r.status} {r.text()[:200]}")
            fid = r.json()["id"]; pa = ca.new_page(); s.goto(f"/?file={fid}&test", page=pa)
            if not wait(lambda: state(pa).get("fileId") == fid, 60): invalid("the new spreadsheet did not open")
            pa.bring_to_front(); pa.mouse.click(600, 500); paste(pa, "B2", "one")
            if not wait(lambda: heard(pa, "welcome"), 90): invalid("no live connection")
            quiet(pa); there = lambda c: wait(lambda: cells(pa) == in_file(own, s.base, fid) == c, 30)
            check(there({"B2": "one"}), f"{b} 11: a paste as the first thing in a new spreadsheet is in the file", [cells(pa), in_file(own, s.base, fid)])
            key(pa, "Control+z"); check(there({}), f"{b} 11: Ctrl+Z takes it back", [cells(pa), in_file(own, s.base, fid)])
            key(pa, "Control+y"); check(there({"B2": "one"}), f"{b} 11: Ctrl+Y brings it back", [cells(pa), in_file(own, s.base, fid)]); shot(pa, "11-new")

        def release():
            """Tabs of the release before this one are open and being typed in while ours starts."""
            outside("old")(); openfile("xlsx")
            for p in (pa, pb): p.evaluate("window.__old = true")
            for i in range(1, 4):
                for p, col, who in ((pa, "A", "ada"), (pb, "B", "ben")): type_in(p, f"{col}{i}", f"{who}{i}"); want[f"{col}{i}"] = f"{who}{i}"
            same("10 the old release")
            # Ada has a cell open; Ben goes on typing values.
            at(pa, "D1"); pa.bring_to_front(); pa.keyboard.type("half typed"); drawn(pa); done = outside("new")
            for i in range(4, 16): type_in(pb, f"B{i}", f"ben{i}"); want[f"B{i}"] = f"ben{i}"
            done(); shot(pa, "10-ada-1"); shot(pb, "10-ben-1")
            fresh = lambda p: p.evaluate("window.__old !== true") and heard(p, "welcome") > 0 and state(p).get("fileId") == fid
            check(wait(lambda: fresh(pa), 90), f"{b} 10: Ada's old tab, with nothing waiting, loads the new release by itself"); time.sleep(2); shot(pa, "10-ada-2")
            key(pa, "Enter"); time.sleep(1); mine = cells(pa)
            check(mine.get("D1") == "half typed", f"{b} 10: the cell Ada had open is still there with her text", mine.get("D1")); want["D1"] = "half typed"
            by_itself = wait(lambda: fresh(pb), 20); time.sleep(2); shot(pb, "10-ben-2")
            print(f"NOTE {b} 10: Ben's tab, typed in all the time: {'loaded the new release by itself' if by_itself else 'stays on the old one'}, its line says {line(pb)!r}", flush=True)
            # His old tab may put its box up between two keys: that one value then goes to the box, and Enter closes it unread (the
            # release before this one does that). Said, and typed again as a person would; a second one gone is a FAIL.
            theirs = cells(pb); eaten = [i for i in range(4, 16) if f"B{i}" not in theirs]; boxed = len(eaten) == 1 and not by_itself
            if boxed: print(f"KNOWN (old release) {b} 10: B{eaten[0]} is not on Ben's screen: his old tab's box came up just then and took it", flush=True); type_in(pb, f"B{eaten[0]}", f"ben{eaten[0]}"); time.sleep(8)
            theirs, file = cells(pb), in_file(own, s.base, fid); missing = sorted(set(want) - set(file))
            check(all(theirs.get(f"B{i}") == f"ben{i}" for i in range(1, 16)), f"{b} 10: nothing Ben typed is gone from his screen", theirs)
            if missing:  # a tab that can't join any more and was typed in: its state goes into a copy, and a box says so
                near = [f for f in own.request.get(s.base + "/api/files").json()["files"] if f["name"].startswith(name_of[0]) and "conflicted copy" in f["name"]]
                kept = in_file(own, s.base, near[0]["id"]) if len(near) == 1 else {}
                print(f"NOTE {b} 10: not in the file {missing}; copies next to it: {[f['name'] for f in near]}", flush=True)
                check(all(kept.get(c) == want[c] for c in missing), f"{b} 10: what Ben typed that is not in the file is in one copy next to it", kept)
                check(boxed or a_box(pb, "10-ben-box"), f"{b} 10: and a box says so", "it came while he typed" if boxed else "")
                for c in missing: want.pop(c)
            if not by_itself:
                s.goto(f"/?file={fid}&test", page=pb)
                if not wait(lambda: fresh(pb), 90): invalid("Ben's tab does not load again")
                time.sleep(2); shot(pb, "10-ben-3")
            same("10 after the release")

        if FROM <= 8:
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
            copy(pa, "A1:A2", "ada1", "ada2"); lag(pa, SLOW)
            n = heard(pa, "rejected"); type_in(pb, "E5", "ben-e5"); paste(pa, "F4", "ada1", "ada2"); type_in(pa, "H1", "ada-h1")
            box(pa, n); lag(pa, 0); quiet(pa); want.update(E5="ben-e5", H1="ada-h1")
            same("3 a late paste refused, typing kept")
            paste(pa, "F4", "ada1", "ada2"); want.update(F4="ada1", F5="ada2")
            same("3 the paste done again")

            # 4. A late paste and Ctrl+Z before she hears of the refusal: her step before it is not undone.
            quiet(pa); lag(pa, SLOW)
            n = heard(pa, "rejected"); type_in(pb, "E6", "ben-e6"); paste(pa, "J4", "ada1", "ada2"); key(pa, "Control+z")
            box(pa, n); lag(pa, 0); quiet(pa); want["E6"] = "ben-e6"
            same("4 undo after a refused paste")

            # 5. A late paste, a row put in, and a cell still being typed in: all of it goes, and nothing lands elsewhere.
            quiet(pa); lag(pa, SLOW)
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

            # 6b. Offline Ada pastes where Ben types a newer value; then she types two values and undoes the second with
            # Ctrl+Z, and once more, which is too much: said, and nothing else goes. Back again: the paste is refused, in a box.
            copy(pa, "L1", "off1"); quiet(pa); w, n, u = heard(pa, "welcome"), heard(pa, "rejected"), sent(pa, "undo")
            pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1)
            type_in(pb, "R4", "ben newer"); paste(pa, "R4", "off1"); type_in(pa, "R9", "stays"); type_in(pa, "R10", "taken back")
            key(pa, "Control+z"); time.sleep(0.5); mine = cells(pa)
            if heard(pa, "welcome") > w: invalid("Ada was not offline")
            check(mine.get("R4") == "off1" and mine.get("R9") == "stays" and "R10" not in mine, f"{b} 6b: offline, Ctrl+Z took her last value back", mine)
            check(cells(pb).get("R4") == "ben newer", f"{b} 6b: Ben's value is in", cells(pb))
            pa.evaluate("window.__down = false")
            if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
            if check(wait(lambda: heard(pa, "rejected") > n, 20), f"{b} 6b: the paste made offline over his newer value is refused"): box(pa, n)
            want.update(R4="ben newer", R9="stays"); same("6b a paste made offline does not go over his newer value")
            want.clear(); want.update(in_file(own, s.base, fid))  # already judged: the rest goes on from what there is
            check(sent(pa, "undo") == u, f"{b} 6b: no undo was kept for later")
            n = sent(pa, "undo"); quiet(pa); pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1); key(pa, "Control+z")
            check(a_box(pa, "undo-offline"), f"{b} 6b: an undo that can't be done offline is said")
            pa.evaluate("window.__down = false")
            if not wait(lambda: heard(pa, "welcome") > w + 1, 90): invalid("Ada did not come back")
            same("6b nothing was undone"); check(sent(pa, "undo") == n, f"{b} 6b: and none is asked for later")

            # 7. The connection is cut in the middle of quick typing on both sides, three times. Ben only fills cells, so every value
            # goes in and nothing is said; a message is closed and named here, so that the parts after this one can go on.
            told(pa); told(pb)
            for k in range(3):
                w = heard(pa, "welcome")
                for i in range(1, 9):
                    if i == 4: quiet(pa); pa.evaluate("window.__live.close()")
                    for p, col, who in ((pa, "P", "a"), (pb, "Q", "b")):
                        c = f"{col}{k * 8 + i}"; type_in(p, c, f"{who}{k}x{i}"); want[c] = f"{who}{k}x{i}"
                if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
                said = told(pa) + told(pb)
                check(not said, f"{b} 7: no message after coming back, time {k + 1}", said)
            same("7 cut while typing")
            want.clear(); want.update(in_file(own, s.base, fid))  # already judged

            # 7b. Ada is typing below everything in her column while the connection is away. Ben fills a cell one row higher: hers goes in,
            # nothing is said. Then he puts a row in above, over filled ones: another row may be at her place now, so what she typed is named and entered nowhere.
            def away_while_typing(cell, text, ben):
                quiet(pa); w = heard(pa, "welcome"); at(pa, cell); pa.bring_to_front(); pa.keyboard.type(text); drawn(pa)
                pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1); ben(); quiet(pb)
                if heard(pa, "welcome") > w: invalid("Ada was not away")
                pa.evaluate("window.__down = false")
                if not wait(lambda: heard(pa, "welcome") > w, 90): invalid("Ada did not come back")
                time.sleep(1); shot(pa, "7b-back"); key(pa, "Enter"); time.sleep(1)
                on = state(pa).get("selection"); return on, told(pa)
            on, said = away_while_typing("P31", "p31", lambda: type_in(pb, "Q30", "q30")); want.update(P31="p31", Q30="q30")
            check(not said, f"{b} 7b: Ben typed a row higher: no message", said); check(on == "P32", f"{b} 7b: and Enter went on", on)
            same("7b the cell that was open is in the file")
            was = in_file(own, s.base, fid); want.clear()  # already judged; the row goes in at 30
            for c, v in was.items(): col, row = re.fullmatch(r"([A-Z]+)(\d+)", c).groups(); want[f"{col}{int(row) + (int(row) >= 30)}"] = v
            if "P32" not in want or "P32" in was: invalid(f"no filled cell goes down {sorted(want)[-10:]}")
            on, said = away_while_typing("P36", "not in", lambda: run(pb, "home.insertRows", rows="30:30"))
            check([t for t, *_ in said] == ["Not entered", "Check where you are"] and "P36" in (said[0][1] or "") and said[0][2].endswith("\n\nnot in"),
                  f"{b} 7b: a row put in above: she is told to look, and what was typed is named", (on, said))
            same("7b a row put in above")

            # 8. Cut while something of Ada's is on its way. `before`: the server never got it; `after`: it did, she did not
            # hear so. A row put in and Ben's own value on top of hers show whether anything ran twice.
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
                else:
                    type_in(pb, "V1", "ben meanwhile"); want.update(T1="ada before", V1="ben meanwhile"); time.sleep(1)
                    if "T1" in cells(pb): invalid("the server got it")
                cut_and_back(); settles(f"8 typing and a row, cut {when} the server got them", dict(want), {})
            for when, held, row in (("before", "Out", 1), ("after", "In", 2)):
                type_in(pa, f"X{row}", f"stays {when}"); type_in(pa, f"Y{row}", f"undone {when}")
                want.update({f"X{row}": f"stays {when}", f"Y{row}": f"undone {when}"}); same(f"8 undo, {when}")
                quiet(pa); n = sent(pa, "undo"); pa.evaluate(f"window.__lag{held} = 600000"); key(pa, "Control+z")
                if not wait(lambda: sent(pa, "undo") == n + 1, 5): invalid("no undo on its way")
                undone = f"Y{row}"
                if when == "after" and not wait(lambda: undone not in cells(pb), 20): invalid("the server did not get the undo")
                if when == "before" and undone not in cells(pb): invalid("the server got the undo")
                want.pop(undone); cut_and_back(); settles(f"8 undo, cut {when} the server got it", dict(want), {})
            type_in(pa, "Z2", "ada last"); type_in(pb, "Z3", "ben last"); want.update(Z2="ada last", Z3="ben last"); same("8 after it all")
            ok = wait(lambda: state(pa).get("saveStatus", "").startswith("Saved") and state(pb).get("saveStatus", "").startswith("Saved"), 20)
            check(ok, f"{b}: the title row says Saved on both screens", [state(p).get("saveStatus") for p in (pa, pb)])
        if not OUTSIDE:
            if FROM <= 11: alone(False); alone(True); early("alone")
            early("with Ben"); brand_new()
        for kind in ("xlsx", "csv") if OUTSIDE and FROM <= 9 else ():
            openfile(kind); cut_restart_back(kind); restart_while_typing(kind); save_fails(kind)
        if BY_WORKS and not sum(BY_WORKS): print("INVALID: `save_works` never came: run part 9 again", flush=True); FAILS.append("save_works never came")
        if OUTSIDE: release()
        else: print("SKIPPED parts 9 and 10 (argument `outside`)", flush=True)
        shot(pa, "end")
        # The check itself sees a missing value.
        run(pa, "cell.set", cell="Z1", input="not expected"); check(cells(pa) != want, "control: a difference is noticed")


main()
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
