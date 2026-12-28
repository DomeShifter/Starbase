#!/usr/bin/env python3
"""Card 528 slice A: two people in one spreadsheet. Ada types in a cell (real keyboard); before she presses Enter, Ben changes
the sheet. Enter then enters her text in her own cell or, when that cell's place changed, writes nothing and says so with her
whole text, which can be copied. One line per case; both screens hold the same at the end.
Card 706: it says so in the bar, which takes no keys. The line under the message names the cell where it is now. `LOOKS`: nobody
says what moved (a lost connection, a sort) or her row was deleted; her place stays at its address and the bar says "Check where you
are" before she goes on. `NEXT`: the same, but nothing really moved (Ben changed a value beside hers while she was cut off), and the
value she types right after Enter is in the cell below. `undo`: her own Ctrl+Z and Ben's, with no cell open; no message comes, and
a row that Ben puts back takes her place along.
`both`: both fill the list for a while, Ben puts filled rows in above, Ada types on, now and then with a cell open: every value is in the row she meant.
`reconnect` cuts Ada's connection while Ben works; `whole file again` keeps his change from her and then asks the server for
the file, as the app does when its copy differs.
Card 533: the same for a formula whose cells moved while her own cell did not, and for a day picked in a cell's calendar
(`CAL`: the day is clicked where it stood, so a calendar that closed leaves nothing to write).
When her whole sheet is deleted a box says it, and the page itself looks different: that case takes the corner anew (`GONE`). A box that came too
early would be closed by her own Enter and then miss, so it still fails.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card528-open-cell-two-people-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (a control that fails, no live connection)."""
import json, os, re, secrets, sys, time
from datetime import date
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
B = os.environ.get("SBK_BROWSER") or "chromium"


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


def cells(p):
    """Reads through the selection: never on a tab where a cell is open."""
    run(p, "selection.set", range="A1:H20"); st = state(p)
    return {a: t for a, t in (st.get("cells") or []) if t}


ROWS = [["Name", "Price", "Qty", "Note"]] + [[f"r{i}", f"Price r{i}", str(99 + i), f"Note r{i}"] for i in range(1, 10)]
SORT = {"range": "A1:D10", "header": True, "keys": [{"column": "A", "order": "desc"}]}
# name, before anybody types, what Ada types, what Ben does, who Ben is, whether Enter enters it (GONE: her sheet is deleted; NEXT, LOOKS: above)
GONE, NEXT, LOOKS = None, 0, ""
KEYS_PASTE = [("KEYS", ["D8", "Control+c", "D15", "Control+v"])]
TWO = [("home.insertSheet", {"name": "Two"}), ("sheet.activate", {"sheet": 0})]
DATES = [("data.validation", {"range": "B5", "type": "date", "operator": "between", "formula1": "1", "formula2": "2958465"})]
CASES = [
    ("control: Ben types elsewhere", [], "hers", [("cell.set", {"cell": "D8", "input": "ben"})], "bob", True),
    ("row inserted above", [], "hers", [("home.insertRows", {"rows": "2:2"})], "bob", False),
    ("row inserted above, by herself in a second tab", [], "hers", [("home.insertRows", {"rows": "2:2"})], "ada", False),
    ("row inserted above, formula", [], "=", [("home.insertRows", {"rows": "2:2"})], "bob", False),
    ("formula, row inserted between her cell and what it points to", [], "=C9", [("home.insertRows", {"rows": "7:7"})], "bob", False),
    ("formula, row inserted below all", [], "=C9", [("home.insertRows", {"rows": "12:12"})], "bob", True),
    ("calendar, row inserted above", DATES, "CAL", [("home.insertRows", {"rows": "2:2"})], "bob", False),
    ("calendar, row inserted below", DATES, "CAL", [("home.insertRows", {"rows": "8:8"})], "bob", True),
    ("row inserted below", [], "hers", [("home.insertRows", {"rows": "8:8"})], "bob", True),
    ("row deleted above", [], "hers", [("home.deleteRows", {"rows": "2:2"})], "bob", False),
    ("her row deleted", [], "hers", [("home.deleteRows", {"rows": "5:5"})], "bob", LOOKS),
    ("column inserted left", [], "hers", [("home.insertColumns", {"cols": "A:A"})], "bob", False),
    ("sorted", [], "hers", [("data.sort", SORT)], "bob", LOOKS),
    ("sheet deleted", TWO, "hers", [("home.deleteSheet", {"sheet": 0})], "bob", GONE),
    ("keys: pasted far away, a value", [], "hers", KEYS_PASTE, "bob", True),
    ("keys: pasted far away, half a word in the formula bar", [], "BAR", KEYS_PASTE, "bob", True),
    ("keys: pasted far away, a formula", [], "=", KEYS_PASTE, "bob", True),
    ("keys: cut and pasted far away", [], "hers", [("KEYS", ["D8", "Control+x", "D15", "Control+v"])], "bob", True),
    ("keys: typed and undone elsewhere", [], "hers", [("KEYS", ["D15", "x", "Enter", "Control+z"])], "bob", True),
    ("keys: undo of a row inserted above", [], "hers", [("BEFORE", ("home.insertRows", {"rows": "2:2"})), ("KEYS", ["Control+z"])], "bob", False),
    ("reconnect after a row inserted above", [], "hers", [("DOWN", None), ("home.insertRows", {"rows": "2:2"}), ("UP", None)], "bob", LOOKS),
    ("reconnect, nothing moved", [], "hers", [("DOWN", None), ("cell.set", {"cell": "D15", "input": "ben"}), ("UP", None)], "bob", True),
    ("reconnect after Ben filled a cell in her row", [], "hers", [("DOWN", None), ("cell.set", {"cell": "F5", "input": "ben"}), ("UP", None)], "bob", True),
    ("reconnect after Ben filled a cell in her column", [], "hers", [("DOWN", None), ("cell.set", {"cell": "B14", "input": "ben"}), ("UP", None)], "bob", True),
    ("reconnect after Ben changed a value in her row", [], "hers", [("DOWN", None), ("cell.set", {"cell": "D5", "input": "ben"}), ("UP", None)], "bob", NEXT),
    ("whole file again after Ben changed a value in her row", [], "hers", [("DEAF", None), ("cell.set", {"cell": "D5", "input": "ben"}), ("AGAIN", None)], "bob", NEXT),
    ("whole file again after a row inserted above", [], "hers", [("DEAF", None), ("home.insertRows", {"rows": "2:2"}), ("AGAIN", None)], "bob", LOOKS),
    ("whole file again, nothing moved", [], "hers", [("DEAF", None), ("cell.set", {"cell": "D15", "input": "ben"}), ("AGAIN", None)], "bob", True),
]
FAILS, WRONG, LOST, LOOKED = [], [], [], []
SHIM = """(() => { const W = window.WebSocket, od = Object.getOwnPropertyDescriptor(W.prototype, 'onmessage'); window.__down = window.__deaf = false; window.__missed = 0; window.__live = null; const send = W.prototype.send;
 W.prototype.send = function (d) { if (typeof d === 'string' && d.includes('"hello"')) window.__live = this; return send.call(this, d); };
 Object.defineProperty(W.prototype, 'onmessage', { configurable: true, get() { return this.__f; }, set(f) { this.__f = f;
   od.set.call(this, f && (e => { if (window.__deaf && typeof e.data === 'string' && e.data.includes('"applied"')) window.__missed++; else f.call(this, e); })); } });
 window.WebSocket = new Proxy(W, { construct(t, a) { return window.__down ? new t('ws://127.0.0.1:9/') : new t(...a); } }); })();"""


def main():
    with session(browser=B, verify_theme=False) as s:
        def ctx(user, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1200, "height": 800})
            c.add_init_script(_store_js(False)); c.add_init_script(SHIM); _login(c, s.base, user, pw); return c
        ca, cb = ctx("ada", "adapassword"), ctx("bob", "bobspassword")

        def openp(c, fid):
            p = c.new_page(); p.applied = p.welcome = p.reset = 0

            def got(d):
                d = d if isinstance(d, str) else ""
                p.applied += '"applied"' in d or not d; p.welcome += '"welcome"' in d or not d; p.reset += '"reset"' in d or not d
            p.on("websocket", lambda w: w.on("framereceived", got))
            s.goto(f"/?file={fid}&test", page=p)
            if not wait(lambda: state(p).get("fileId") == fid and p.welcome > 0 and state(p).get("live"), 90): invalid("no live connection")
            p.mouse.click(600, 500); time.sleep(0.5); return p

        def corner(p): p.bring_to_front(); return p.screenshot(clip={"x": 1040, "y": 694, "width": 8, "height": 6})

        def copied(p, button):
            """The words in the box, selected with the mouse and copied, or what the bar's Copy text button (`button`) copies, as
            another page gets them with Ctrl+V."""
            q = p.context.new_page(); q.set_content("<textarea id=t>nothing copied</textarea>"); q.bring_to_front()
            q.click("#t"); q.keyboard.press("Control+a"); q.keyboard.press("Control+c"); p.bring_to_front(); time.sleep(0.4)
            if button: p.mouse.click(*button)
            else: marks(p)
            time.sleep(0.8)
            q.bring_to_front(); q.click("#t"); q.keyboard.press("Control+a"); q.keyboard.press("Control+v"); time.sleep(0.4)
            got = q.input_value("#t"); q.close(); p.bring_to_front(); time.sleep(0.3); return got

        def marks(p):
            p.mouse.move(394, 373); time.sleep(0.2); p.mouse.down(); p.mouse.move(500, 400, steps=6); p.mouse.move(700, 424, steps=6); p.mouse.up(); time.sleep(0.4)
            p.keyboard.press("Control+c")

        def new():
            r = ca.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c528'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: invalid(f"new {r.status}")
            fid = r.json()["id"]
            r = ca.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: invalid(f"share {r.status}")
            return fid

        def both(name):
            fid = new(); pa = openp(ca, fid); run(pa, "range.setValues", range="A1:D10", values=ROWS, parse=True)
            pb = openp(cb, fid)
            if not wait(lambda: cells(pb).get("B5") == "Price r4", 20): invalid(f"{name}: Ben does not see the values")
            run(pa, "selection.set", range="B2"); time.sleep(0.4); pa.bring_to_front(); refused = []

            def ben(n):
                heard = pa.applied
                run(pb, "home.insertRows", rows="2:2"); run(pb, "cell.set", cell="A2", input=f"ben{n}")
                if not wait(lambda: (pa.wait_for_timeout(100), pa.applied >= heard + 2)[1], 20): invalid(f"{name}: Ada's tab never heard of it")
                pa.wait_for_timeout(400); pa.bring_to_front()
            for n in range(1, 10):
                if n % 3 == 1: ben(n)
                pa.keyboard.type(f"v{n}")
                if n % 3 == 2: ben(n); refused.append(n)
                pa.keyboard.press("Enter"); pa.wait_for_timeout(300)
            time.sleep(1.5); bar = state(pa).get("arrived") or {}
            pa.screenshot(path=os.path.join(s.shots, f"{B}-both.png"))
            now = cells(pb); same = wait(lambda: cells(pa) == cells(pb), 15)
            row = {v: a[1:] for a, v in now.items() if a[0] == "A"}
            got = {i: now.get("B" + row[f"r{i}"]) for i in range(1, 10)}
            want = {i: f"Price r{i}" if i in refused else f"v{i}" for i in range(1, 10)}
            others = [a for a, v in now.items() if re.fullmatch(r"v\d", v) and got.get(int(v[1:])) != v]
            ok = got == want and not others and same and bar.get("count") == len(refused) and bar["text"].endswith(f"not entered:\n\nv{refused[-1]}")
            if not ok: FAILS.append(name)
            if others: WRONG.append(name)
            print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | the list {got} | elsewhere {others} | the bar {bar} | same screens {bool(same)}", flush=True)
            for p in (pa, pb): p.close()

        def undo(name):
            fid = new(); pa = openp(ca, fid); run(pa, "range.setValues", range="A1:D10", values=ROWS, parse=True)
            pb = openp(cb, fid)
            if not wait(lambda: cells(pb).get("B5") == "Price r4", 20): invalid(f"{name}: Ben does not see the values")
            run(pa, "selection.set", range="A11"); time.sleep(0.4); pa.bring_to_front(); seen = {}

            def told(what, cell, want):
                """What the file holds in `cell` and whether Ada's bar says anything."""
                got = wait(lambda: cells(pb).get(cell) == want, 15); time.sleep(1); bar = state(pa).get("arrived") or {}
                seen[what] = (bool(got), bar.get("title"))
                if bar.get("title") == "Check where you are": LOOKED.append(f"{name}: {what}")

            def heard(do):
                n = pa.applied; do()
                if not wait(lambda: (pa.wait_for_timeout(100), pa.applied > n)[1], 20): invalid(f"{name}: Ada's tab never heard of it")
                pa.wait_for_timeout(400)

            def key(p, k): p.bring_to_front(); p.keyboard.press(k)
            pa.keyboard.type("x"); pa.keyboard.press("Enter"); told("she types x", "A11", "x")
            pa.bring_to_front(); pa.keyboard.press("Control+z"); told("she takes it back", "A11", None)
            run(pa, "selection.set", range="A11")
            heard(lambda: run(pb, "cell.set", cell="D15", input="ben")); heard(lambda: key(pb, "Control+z")); told("Ben takes a value back", "D15", None)
            run(pa, "selection.set", range="B5")
            heard(lambda: run(pb, "home.deleteRows", rows="2:2")); heard(lambda: key(pb, "Control+z")); told("Ben puts a row back", "B5", "Price r4")
            pa.bring_to_front(); pa.keyboard.type("v"); pa.keyboard.press("Enter"); told("she types over her price", "B5", "v")
            pa.screenshot(path=os.path.join(s.shots, f"{B}-undo.png"))
            ok = all(v == (True, None) for v in seen.values())
            if not ok: FAILS.append(name)
            print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | (as meant, message) {seen}", flush=True)
            for p in (pa, pb): p.close()

        only = [a[5:] for a in sys.argv[1:] if a.startswith("only=")]
        for n, (name, setup, typed, ops, who, enters) in enumerate(CASES):
            if only and not any(name.startswith(o) for o in only): continue
            fid = new()
            pa = openp(ca, fid)
            run(pa, "range.setValues", range="A1:D10", values=ROWS, parse=True)
            for i, p in setup: run(pa, i, **p)
            pb = openp(cb if who == "bob" else ca, fid)
            if not wait(lambda: cells(pb).get("B5") == "Price r4", 20): invalid(f"{name}: Ben does not see the values {cells(pb)}")
            hers = "B5"
            for i, p in ops:
                if i == "BEFORE":
                    run(pb, p[0], **p[1]); hers = "B6"
                    if not wait(lambda: cells(pa).get(hers) == "Price r4", 20): invalid(f"{name}: Ada does not see the row")
            run(pa, "selection.set", range="C3"); c3 = wait(lambda: state(pa).get("activeXY"), 10)
            run(pa, "selection.set", range=hers); time.sleep(0.4)
            pa.bring_to_front(); clear = corner(pa)
            if typed == "=":
                pa.keyboard.type("="); time.sleep(0.5); pa.mouse.click(*c3); time.sleep(0.5); pa.keyboard.type("*2"); whole = "=C3*2"
            elif typed == "CAL":
                pa.keyboard.press("F2"); whole = ""
                day = wait(lambda: state(pa).get("datePicker") and (state(pa).get("targets") or {}).get("date-picker:today"), 10)
                if not day: invalid(f"{name}: no calendar")
            elif typed == "BAR":
                pa.mouse.click(600, 128); time.sleep(0.5); pa.keyboard.press("Control+a"); pa.keyboard.type("he"); whole = "he"
            else: pa.keyboard.type(typed); whole = typed
            time.sleep(0.6); shot = re.sub(r"\W+", "-", f"{B}-{n:02}-{name}")
            heard = pa.applied; back = pa.welcome
            for i, p in ops:
                if i == "BEFORE": continue
                if i == "DOWN": pa.evaluate("window.__down = true; window.__live.close()"); time.sleep(1); continue
                if i == "UP":
                    time.sleep(1.5); pa.evaluate("window.__down = false"); pa.bring_to_front()
                    if not wait(lambda: (pa.wait_for_timeout(100), pa.welcome > back)[1], 60): invalid(f"{name}: Ada did not come back")
                    heard = -1; continue
                if i == "DEAF": pa.evaluate("window.__deaf = true"); continue
                if i == "AGAIN":
                    if not wait(lambda: (pa.wait_for_timeout(100), pa.evaluate("window.__missed") > 0)[1], 20): invalid(f"{name}: nothing was kept from Ada")
                    old = pa.reset; pa.evaluate("window.__deaf = false; window.__live.send(JSON.stringify({t: 'resync'}))")
                    if not wait(lambda: (pa.wait_for_timeout(100), pa.reset > old)[1], 40): invalid(f"{name}: the whole file did not come")
                    heard = -1; continue
                if i != "KEYS": run(pb, i, **p); continue
                for k in p:
                    if re.fullmatch(r"[A-Z]\d+", k): run(pb, "selection.set", range=k)
                    else: pb.bring_to_front(); pb.keyboard.press(k)
                    pb.wait_for_timeout(1500)
            if not wait(lambda: (pa.wait_for_timeout(100), pa.applied > heard)[1], 20): invalid(f"{name}: Ada's tab never heard of it")
            time.sleep(1.5); before = cells(pb)
            pa.bring_to_front(); time.sleep(0.6); clear = corner(pa) if enters is GONE else clear
            first = state(pa).get("arrived") or {}; early = corner(pa) != clear or bool(first)
            looks = enters is LOOKS or enters is NEXT
            if first.get("title") == "Check where you are": LOOKED.append(name)
            pa.screenshot(path=os.path.join(s.shots, shot + "-0heard.png"))
            if typed == "CAL":
                still = bool(state(pa).get("datePicker")); pa.mouse.click(*day); time.sleep(2); pa.keyboard.press("Escape"); time.sleep(0.8)
                pa.screenshot(path=os.path.join(s.shots, shot + "-1day-clicked.png")); after = cells(pb)
                same = wait(lambda: cells(pa) == cells(pb), 15)
                moved = {k: (before.get(k), after.get(k)) for k in sorted({*before, *after}) if before.get(k) != after.get(k)}
                today = (date.today() - date(1899, 12, 30)).days  # the state holds a date as its number; midnight may pass
                ok = same and still == enters and (list(moved) == [hers] and moved[hers][1] in (str(today), str(today - 1)) if enters else not moved)
                if not ok: FAILS.append(name)
                if any(k != hers or not enters for k in moved): WRONG.append(name)
                print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | the day changed {moved} | calendar still open before the click {still} | same screens {bool(same)}", flush=True)
                for p in (pa, pb): p.close()
                continue
            pa.keyboard.type("12"); time.sleep(0.5)
            whole += "12"
            pa.screenshot(path=os.path.join(s.shots, shot + "-1typing-on.png"))
            pa.keyboard.press("Enter")
            if enters is NEXT: pa.keyboard.type("next"); pa.keyboard.press("Enter")
            time.sleep(2)
            pa.screenshot(path=os.path.join(s.shots, shot + "-2entered.png")); box = (looks or not early) and corner(pa) != clear
            after = cells(pb)
            clip = None; bar = state(pa).get("arrived") or {}
            if box: clip = copied(pa, None); pa.keyboard.press("Escape"); time.sleep(0.8)
            elif bar:
                button = (state(pa).get("targets") or {}).get("arrived:copy")
                clip = bar["text"] + "\n" + (copied(pa, button) if button else "no Copy text button")
            same = wait(lambda: cells(pa) == cells(pb), 15)
            moved = {k: (before.get(k), after.get(k)) for k in sorted({*before, *after}) if before.get(k) != after.get(k)}
            want = {hers: ("Price r4", whole)} if enters else {"B6": ("Price r5", "next")} if enters is NEXT else {}
            at = next((a for a, t in before.items() if t == "Price r4" and not looks), hers)
            text = clip is not None and "so this was not entered" in clip and clip.rstrip().endswith("\n" + whole)
            if enters is not GONE and not enters: text = clip == f"{bar.get('text')}\n{whole}" and bar["title"] == "Not entered" and bar["text"].endswith("not entered:\n\n" + whole) and bar["foot"].startswith(f"{at} ") and bar["count"] == 1 + looks
            ok = moved == want and same and (text if not enters else clip is None) and early == looks and (not looks or first.get("title") == "Check where you are") and box == (enters is GONE)
            wrong = {k: v for k, v in moved.items() if k not in want}; lost = not text and hers not in moved
            if wrong: WRONG.append(name)
            if lost: LOST.append(name)
            if not ok: FAILS.append(name)
            print(f"{'PASS' if ok else 'FAIL'} {B} | {name} | Enter changed {moved} | box at once {early}, after Enter {box} | in the bar {bool(bar)} | its words and what was copied: {clip!r} | same screens {bool(same)}", flush=True)
            if name.startswith("control") and not ok: invalid(f"the control went wrong: {moved}")
            for p in (pa, pb): p.close()
        if not only or "undo" in only: undo("undo with no cell open")
        if not only or "both" in only: both("both fill the list")
    print(f"DONE {B}: failed {FAILS}; values in a wrong place {len(WRONG)} {WRONG}; values lost {len(LOST)} {LOST}; 'Check where you are' {len(LOOKED)} times {LOOKED}", flush=True)
    sys.exit(1 if FAILS else 0)


main()
