#!/usr/bin/env python3
"""Card 419: two people type in one spreadsheet (real keyboard) while the server restarts, 5 times. Nothing typed may be
lost or be there twice: both screens and the file hold exactly what was typed, and each round's inserted row is there once.
A value may be left out only when a message in the bar names it, with its cell and its whole text: refused because the other
one's inserted row reached the server first (card 529), or not entered because its place may have moved (card 706). Neither in
its cell nor named, named and in its cell too, or named with another cell or text: FAIL. A box, which takes the keys: FAIL.
The browser can't restart the server, so there are two ways to run it:
  restart    (argument) whoever runs this restarts the test container (as a release does, `docker restart -t 10`) each time
             a line "RESTART NOW <n>" is printed: the whole of card 419
  (default)  the check cuts both people's connections itself: only the tabs' half (they come back, send what is not
             answered once, and nobody's typing is written over)
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card419-restart-typing-input.py [restart] [rounds=7]
Exit 1 on any FAIL, 3 when the test itself is broken (no restart seen, no live connection)."""
import io, json, os, re, secrets, sys, time, zipfile
import xml.etree.ElementTree as ET
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
ROUNDS = int(next((a[7:] for a in sys.argv[1:] if a.startswith("rounds=")), 5))
RESTART = "restart" in sys.argv[1:]
FAILS = []
# Notes what goes over the live connection (for the report of a failure) without changing anything.
SPY = r"""(() => { const P = WebSocket.prototype, od = Object.getOwnPropertyDescriptor(P, 'onmessage'), send = P.send; window.__welcomes = 0; window.__log = []; window.__live = null;
 const note = (way, d) => { if (typeof d !== 'string') { window.__log.push([Math.round(performance.now()), way, 'binary']); return; }
   const j = JSON.parse(d), c = j.c || {}; if (j.t === 'welcome' && way === 'got') window.__welcomes++;
   if (['presence', 'people', 'check'].includes(j.t)) return;
   const q = c.change && c.change.c && c.change.c.params; window.__log.push([Math.round(performance.now()), way, j.t, c.client, c.cseq, c.base, c.seq, q && (q.cell || '') + '=' + (q.input || '')]); };
 P.send = function (d) { if (typeof d === 'string' && d.includes('"hello"')) window.__live = this; note('sent', d); return send.call(this, d); };
 Object.defineProperty(P, 'onmessage', { configurable: true, get() { return od.get.call(this); }, set(f) {
   od.set.call(this, f && (e => { note('got', e.data); f.call(this, e); })); } }); })();"""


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


def cells(p):
    run(p, "selection.set", range="A1:H140")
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


def named(m):
    """The values a message in the bar says are not in the file: [(cell, text)]."""
    if m["title"] == "Not entered":
        cell = re.search(r"(?:^| )([A-Z]+[0-9]+) \u00b7", m["foot"])
        return [(cell and cell[1], m["text"].split("\n\n", 1)[-1])]
    return re.findall(r"^Not put in: ([A-Z]+[0-9]+) \(\u201c(.*)\u201d\)$", m["text"], re.M)


def expected(want, told):
    """`want` without the values that were named, and the names that fit nothing that was typed."""
    left = dict(want); odd = []
    for cell, text in told:
        if left.get(cell) == text: del left[cell]
        else: odd.append((cell, text))
    return left, odd


def sent_twice(p):
    """Changes this tab sent more than once on one connection without being asked to (need_state)."""
    out, sent = [], set()
    for _, way, t, _, cseq, *_ in (e for e in p.evaluate("window.__log") if len(e) > 4):
        if way == "sent" and t == "hello": sent = set()
        elif way == "got" and t == "need_state": sent = {c for c in sent if c < cseq}
        elif way == "sent" and t == "change":
            if cseq in sent: out.append(cseq)
            sent.add(cseq)
    return out


def main():
    if ROUNDS > 7: invalid("at most 7 rounds: the typing would reach the rows below which rows are inserted")
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1200, "height": 800})
            c.add_init_script(_store_js(False)); c.add_init_script(SPY); _login(c, s.base, user, pw); return c
        own, ca, cb = ctx("ada", "adapassword"), ctx("ada", "adapassword"), ctx("bob", "bobspassword")
        r = own.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c419'))}&folder=&token=r{secrets.token_hex(5)}")
        fid = r.json()["id"]
        r = own.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
        if not r.ok: invalid(f"share {r.status}")

        def openp(c):
            p = c.new_page(); s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and p.evaluate("window.__welcomes") > 0, 90): invalid("no live connection")
            p.mouse.click(600, 500); time.sleep(0.5); return p
        pa, pb = openp(ca), openp(cb)

        def read(p):
            """Reads the bar's messages, oldest first, and closes each with its Close."""
            out = []
            for _ in range(40):
                m = state(p).get("arrived")
                if not m: return out
                at = (state(p).get("targets") or {}).get("arrived:close")
                if not at: invalid(f"a message without a Close on screen: {m}")
                p.bring_to_front(); p.screenshot(path=os.path.join(s.shots, f"{b}-told{len(told)}-{len(out)}.png")); p.mouse.click(*at); time.sleep(0.8)
                if (state(p).get("arrived") or {}).get("count", 0) != m["count"] - 1: invalid(f"Close did not close one message: {m}")
                out.append(m)
            invalid("the messages don't end")
        told = []
        run(pa, "cell.set", cell="A120", input="marker")
        want = {"A120": "marker"}
        rows, typed = {"C": 1, "F": 1}, []

        def type_one(p, col, text):
            """One value with the real keyboard; Enter moves down, so the next one follows below."""
            typed.append((f"{col}{rows[col]}", round(p.evaluate("performance.now()"))))
            p.keyboard.type(text); p.keyboard.press("Enter"); want[f"{col}{rows[col]}"] = text; rows[col] += 1
            # In Firefox, keys that arrive within one drawn frame can be taken in the wrong order (Enter after the next
            # value's first letters), with or without a restart (seen 22 Dec with no restart at all). That is another bug,
            # so the next value waits until this Enter has been drawn.
            p.evaluate("() => new Promise(r => { setTimeout(r, 2000); requestAnimationFrame(() => requestAnimationFrame(r)); })")

        for n in range(1, ROUNDS + 1):
            seen = [p.evaluate("window.__welcomes") for p in (pa, pb)]
            run(pa, "selection.set", range=f"C{rows['C']}"); run(pb, "selection.set", range=f"F{rows['F']}")
            for k in range(1, 16):
                if k == 4 and RESTART: print(f"RESTART NOW {n}", flush=True)
                elif k == 4:  # once everything is answered: an answer lost in a cut is another matter than a stop
                    time.sleep(1)
                    for p in (pa, pb): p.evaluate("window.__live.close()")
                type_one(pa, "C", f"a{n}x{k}"); type_one(pb, "F", f"b{n}x{k}")
                if k == 5:  # a change that would show if it were done twice
                    run(pb, "home.insertRows", range="A110")
                    want.pop(f"A{119 + n}", None); want[f"A{120 + n}"] = "marker"
                time.sleep(0.12)
            back = wait(lambda: all(p.evaluate("window.__welcomes") > w for p, w in zip((pa, pb), seen)), 90)
            if not back: invalid(f"round {n}: the tabs did not both come back (with `restart`: did anybody restart the server?)")
            got = {}; told.clear(); boxes = [m for p in (pa, pb) if (m := state(p).get("message"))]

            def same():
                for p in (pa, pb): told.extend(v for m in read(p) for v in named(m))
                got.update(ada=cells(pa), ben=cells(pb), file=in_file(own, s.base, fid)); left, odd = expected(want, told)
                return got["ada"] == got["ben"] == got["file"] == left and not odd
            ok = wait(same, 25); left, odd = expected(want, told)
            diff = {w: sorted(set(left.items()) ^ set(g.items()))[:8] for w, g in got.items()}
            check(ok, f"{b} round {n}: both screens and the file hold exactly the {len(want)} values typed, but the {len(told)} that were named", told if ok else [diff, "named", told, "fit nothing typed", odd])
            check(not boxes, f"{b} round {n}: no box took the keys", boxes)
            if ok:
                # The check itself: each named value would be missed without its name, and one that is there may not be named.
                blind = [v for v in told if got["file"] == expected(want, [t for t in told if t != v])[0]]
                extra = got["file"] == expected(want, told + [("C1", want["C1"])])[0] if "C1" in left else False
                if blind or extra: invalid(f"the comparison does not see an unnamed value {blind} or a named one that is there {extra}")
                want.clear(); want.update(left)
            if not ok:
                for name, p in (("ada", pa), ("ben", pb)):
                    print(f"TRACE {name} typed", [(k, t) for k, t in typed[-34:] if k[0] == ("C" if name == "ada" else "F")], flush=True)
                    print(f"TRACE {name} connection", p.evaluate("window.__log.slice(-90)"), flush=True)
                want.clear(); want.update(got["ada"])
        for name, p in (("ada", pa), ("ben", pb)):
            check(not sent_twice(p), f"{b}: {name}'s tab sent no change twice after reconnecting", sent_twice(p))
        pa.screenshot(path=os.path.join(s.shots, f"{b}-end.png"))
        # The check itself sees a value too many, and one that is gone while nothing names it.
        run(pa, "cell.set", cell="H1", input="not expected"); check(cells(pa) != want, "control: a difference is noticed")
        run(pa, "cell.set", cell="H1", input=""); check(cells(pa) == want, "control: and is gone again")
        gone = next(k for k in want if k[0] == "C"); run(pa, "cell.set", cell=gone, input="")
        check(cells(pa) != expected(want, [])[0] and cells(pa) == expected(want, [(gone, want[gone])])[0], f"control: {gone} is missed unless it is named")


main()
print("DONE fails:", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
