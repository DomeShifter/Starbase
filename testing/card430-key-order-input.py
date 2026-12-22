#!/usr/bin/env python3
"""Card 430: values typed in Sheets with a real keyboard, Enter or Tab after each, land in the cells they were typed for,
also when several keys arrive within one drawn frame.
  (default)   the proof: 60 values per case, on a page that draws every 150 ms and at the page's own pace; then, on the
              slow page: accents from dead keys right after Enter (and inside a value, typed calmly), the tab hidden in
              the middle of typing, a click on another cell, a drag right after fast typing, an arrow after each digit, and Ctrl+V held down
  tab         only the Tab cases of the proof
  fast, dead_keys, accent_inside, hidden_tab, arrows, click, drag, held_paste   only these cases ("fast": the 60-value ones)
  x10         the two accent cases ten times each, to compare two versions
  measure     how often it goes wrong: 200 values per case at normal typing speed (8 keys a second, about 95 words a
              minute) and at 20, 50, 80 and 120 keys a second, on a page at its own pace and on one that draws slowly.
              Prints counts; wrong cells are not a FAIL here.
  normal      1000 values at 8 keys a second on the page at its own pace, then 200 each with frames at least 33, 50, 100
              and 200 ms apart, then 200 in a big sheet (20,000 rows of 20 columns, 40,000 formulas): wrong cells per 1000
              values at which frame time. Only means something on a quiet machine.
Each result names the time between the browser's frames while typing (median and the slowest 5%) and the machine's load.
The keys come from the X server (xdotool), as from a real keyboard: Playwright's own keys wait for Chromium to answer
each one, so several never share a frame there and the fault stayed unseen.
A slow page is made by handing out animation frames only every N ms. The keys themselves are still taken when they are
pressed, as with a page that draws a big sheet slowly, so several wait for the same frame.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-key-order-input.py [measure]
Every case runs whatever the earlier ones gave, and ends in its own RESULT line (PASS, FAIL, INVALID, or KNOWN for card 444). A wrong cell also
prints what the browser did around that value: each key, what it was sent to, the text that came of it, and the frames.
Exit 1 on any FAIL, else 3 when a case itself was broken (keys never shared a frame, a control not noticed)."""
import io, json, os, secrets, subprocess, sys, time, zipfile
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
MEASURE, NORMAL = "measure" in sys.argv[1:], "normal" in sys.argv[1:]
TAB = "tab" in sys.argv[1:]  # only the Tab cases
# A browser of its own for each group: Firefox needs more than the browser kit's 2 GB for all cases in one.
GROUPS = (("fast",), ("dead_keys", "accent_inside"), ("hidden_tab", "arrows"), ("click", "drag", "held_paste"))
ONLY = [a for a in sys.argv[1:] if any(a in g for g in GROUPS)]
REPEAT = next((int(a[1:]) for a in sys.argv[1:] if a[0] == "x" and a[1:].isdigit()), 1)  # x10: the two accent cases 10 times
FAILS, INVALIDS = [], []
# Card 444, "Accents typed as the first letter of a cell get lost": without card 430 this many values of one run lose their
# accent (the worst of 10 runs on main, 22 December). Up to that, and with nothing else wrong, a case is KNOWN, not red.
KNOWN = {("firefox", "dead_keys"): 12, ("chromium", "dead_keys"): 12, ("firefox", "accent_inside"): 0, ("chromium", "accent_inside"): 3}
KNOWNS = []
PAGE_ERRORS = []  # what the page threw and nobody caught: every case fails on one
# Frames no closer together than window.__gap ms; counts key presses per drawn frame.
FRAMES = r"""(() => { const who = () => { const a = document.activeElement; return a ? a.tagName.toLowerCase() : '-'; };
 window.__log = []; const note = window.__note = what => window.__log.push(performance.now().toFixed(1) + ' ' + what);
 for (const t of ['keydown', 'keypress', 'beforeinput', 'input', 'compositionstart', 'compositionend', 'focusin'])
   window.addEventListener(t, e => note(t + ' ' + (e.key || e.data || '') + (e.isComposing ? ' composing' : '') + ' @' + who()), true);
 const raf = window.requestAnimationFrame.bind(window); window.__gap = 0; window.__keys = 0; window.__total = 0; window.__shared = 0; window.__most = 0; let last = 0;
 // A frame asked for can be called off, as the drawing library does when the tab is hidden: under its own number, whether
 // it still waits for its turn or is already with the browser.
 const caf = window.cancelAnimationFrame.bind(window), asked = new Map(); let number = 0;
 window.cancelAnimationFrame = n => { const a = asked.get(n); if (a) { clearTimeout(a.wait); if (a.frame) caf(a.frame); asked.delete(n); } };
 window.requestAnimationFrame = f => { const n = ++number, a = {}; asked.set(n, a); const go = () => a.frame = raf(t => { asked.delete(n); last = performance.now(); if (window.__keys > 1) window.__shared++; window.__most = Math.max(window.__most, window.__keys); window.__keys = 0; note('FRAME'); f(t); note('frame end'); });
   const left = window.__gap - (performance.now() - last); if (left > 1) a.wait = setTimeout(go, left); else go(); return n; };
 window.__times = []; let seen = 0; const probe = t => { if (seen && window.__probe) window.__times.push(t - seen); seen = t; raf(probe); }; raf(probe);
 window.addEventListener('keydown', () => { window.__keys++; window.__total++; }, true); })();"""


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:500], flush=True)
    if not ok: FAILS.append(what)


class Invalid(Exception): pass


def invalid(why): raise Invalid(why)


def tally(name, want, got):
    """How many values are wrong, and how many of those are anything else than the accent alone being gone."""
    bare = str.maketrans("êü", "eu"); wrong = [a for a in want if got.get(a) != want[a]]
    other = [f"{a}: typed {want.get(a)}, shown {got.get(a)}" for a in sorted(set(want) | set(got)) if got.get(a) not in (want.get(a), want.get(a, "").translate(bare))]
    print(f"ACCENTS {name} wrong={len(wrong)} of={len(want)} other={len(other)} {other[:4]} load1={open('/proc/loadavg').read().split()[0]}", flush=True)
    b, case = name.split(); known = 0 < len(wrong) <= KNOWN.get((b, case), 0) and not other
    if known: KNOWNS.append(name); print(f"KNOWN card 444: {name}: {len(wrong)} of {len(want)} values lost their accent, nothing else is wrong", flush=True)
    else: check(not wrong and not other, f"{name}: accents from dead keys", got)
    return wrong, other


def attempt(name, f, *args):
    """One case: its own result, and the next one runs whatever it was."""
    before, known = len(FAILS), len(KNOWNS); PAGE_ERRORS.clear()
    try:
        f(*args)
        check(not PAGE_ERRORS, f"{name}: no uncaught error in the page", PAGE_ERRORS[:3])
    except Exception as e:  # also a browser error: the case could not be judged
        INVALIDS.append(name); print(f"INVALID: {name}: {type(e).__name__ if not isinstance(e, Invalid) else ''} {str(e)[:600]}", flush=True)
        print(f"RESULT INVALID {name}", flush=True); return
    print(f"RESULT {'FAIL' if len(FAILS) > before else 'KNOWN' if len(KNOWNS) > known else 'PASS'} {name}", flush=True)


def big_xlsx():
    """20,000 rows: 18 columns of numbers and 2 of formulas."""
    rows = "".join(f'<row r="{r}">' + "".join(f'<c r="{chr(65 + c)}{r}"><v>{r * (c + 3) % 997}</v></c>' for c in range(18))
                   + f'<c r="S{r}"><f>SUM(A{r}:R{r})</f></c><c r="T{r}"><f>S{r}*2</f></c></row>' for r in range(1, 20001))
    ns, rel = "http://schemas.openxmlformats.org", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    ct = "application/vnd.openxmlformats-officedocument.spreadsheetml"
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'<Types xmlns="{ns}/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="{ct}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{ct}.worksheet+xml"/></Types>')
        z.writestr("_rels/.rels", f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        z.writestr("xl/workbook.xml", f'<workbook xmlns="{ns}/spreadsheetml/2006/main" xmlns:r="{rel}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>')
        z.writestr("xl/_rels/workbook.xml.rels", f'<Relationships xmlns="{ns}/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
        z.writestr("xl/worksheets/sheet1.xml", f'<worksheet xmlns="{ns}/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>')
    return out.getvalue()


def main(group=()):
    """One browser: `group` names its cases."""
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page
        p.add_init_script(FRAMES)
        p.on("pageerror", lambda e: PAGE_ERRORS.append(str(e)[:300]))
        blank = c.new_page(); blank.on("pageerror", lambda e: PAGE_ERRORS.append(str(e)))  # the listener hears one
        blank.evaluate("setTimeout(() => { throw new Error('planted') })"); blank.wait_for_timeout(500); blank.close(); p.bring_to_front()
        if not any("planted" in e for e in PAGE_ERRORS): invalid("an uncaught page error was not noticed")

        def state(): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}

        def run(name, **params):
            r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
            if "err" in r: invalid(f"command {name}: {r}")

        def new_sheet(big=False):
            name = quote(s.unique("c430"))
            r = (c.request.post(s.base + f"/api/files?folder=&name={name}.xlsx", data=big_xlsx()) if big else
                 c.request.post(s.base + f"/api/new?kind=sheet&name={name}&folder=&token=r{secrets.token_hex(5)}"))
            if not r.ok: invalid(f"new sheet: {r.status} {r.text()[:200]}")
            fid = r.json()["id"]
            s.goto(f"/?file={fid}&test", page=p); end = time.time() + 90
            while time.time() < end:
                try:
                    if state().get("fileId") == fid: break
                except Exception: pass
                time.sleep(0.3)
            else: invalid("the sheet did not open")
            p.mouse.click(600, 500); time.sleep(0.5)

        def cells(rng):
            run("selection.set", range=rng); st = state()
            return {a: t for a, t in (st.get("cells") or st.get("selection_cells") or []) if t}

        def case(key, rate, gap, count, big=False):
            """Types `count` values, `rate` keys a second, and compares every cell."""
            col = "V" if big else "A"
            new_sheet(big); run("selection.set", range=f"{col}1")
            p.evaluate(f"() => {{ window.__gap = {gap}; window.__shared = 0; window.__most = 0; window.__total = 0; window.__times = []; window.__probe = true; }}")
            want, keys, took, late, behind = {}, [], 0, 0.0, 0.0

            def send():
                nonlocal took
                t0 = time.perf_counter()
                subprocess.run(["xdotool", "key", "--delay", str(round(1000 / rate)), *keys], check=True)
                took += time.perf_counter() - t0; keys.clear()

            def settled(at):
                """Waits until the page has had no new key for 1 s and has taken them all: the last one brings it to
                cell `at`. Setting the selection earlier would put the values still waiting elsewhere. Says how late."""
                nonlocal late, behind
                here, seen, since, end = 0.0, None, time.time(), time.time() + 60
                while time.time() < end:
                    now = p.evaluate("window.__total"); st = state()
                    if now != seen: seen, since = now, time.time()
                    elif st.get("active") == at and not st.get("editor") and time.time() - since > 1: break
                    elif st.get("active") != at: here = time.time() - since
                    time.sleep(0.1)
                else: check(False, f"{b}: {key}, every key taken within 60 s", f"at {state().get('active')}, not {at}")
                late = max(late, here); behind += here
            for n in range(count):
                text = f"{chr(97 + n % 26) * 2}{n:02d}"
                want[f"{col}{n + 1}" if key == "Enter" else f"{chr(65 + n % 20)}{n // 20 + 1}"] = text
                keys += [*text, "Return" if key == "Enter" else "Tab"]
                if key == "Tab" and n % 20 == 19:  # the next row
                    send(); settled(f"U{n // 20 + 1}"); run("selection.set", range=f"A{n // 20 + 2}")
            if keys: send()
            if key == "Enter": settled(f"{col}{count + 1}")
            shared, most, total = p.evaluate("[window.__shared, window.__most, window.__total]"); p.evaluate("window.__gap = 0")
            sent = sum(len(t) + 1 for t in want.values())
            if total != sent: invalid(f"{sent} keys sent, the page saw {total}")
            frames = p.evaluate("(() => { window.__probe = false; return window.__times.sort((a, b) => a - b); })()")
            if len(frames) < 10: invalid(f"only {len(frames)} frame times")
            mid, slow = (max(gap, round(frames[int(len(frames) * q)])) for q in (0.5, 0.95))
            got = {}
            for row in range(1, count + 6, 100): got.update(cells(f"{col}{row}:{'V' if big else 'T'}{row + 99}"))
            wrong = sorted(k for k in set(want) | set(got) if want.get(k) != got.get(k))
            print(f"CASE {b} {'BIG ' if big else ''}{key} asked={rate}/s real={sent / took:.0f}/s frame>={gap}ms frame time={mid}ms (slowest 5%: {slow}ms) load5={open('/proc/loadavg').read().split()[1]} "
                  f"last key taken {late:.1f} s after it was typed values={count} wrong={len(wrong)} per 1000={1000 * len(wrong) / count:.0f} "
                  f"frames with several keys={shared} most keys in a frame={most} e.g. {[f'{k}: typed {want.get(k)}, shown {got.get(k)}' for k in wrong[:3]]}", flush=True)
            if wrong:
                log = p.evaluate("window.__log"); downs = [i for i, l in enumerate(log) if l.split()[1] == "keydown"]
                for k in [k for k in wrong if k in want][:3]:
                    n = list(want).index(k) * 5  # four letters and the key that ends them
                    print(f"  what the browser did for {k} (typed {want[k]}, shown {got.get(k)}), from the key before it:", flush=True)
                    for l in log[downs[max(n - 1, 0)]:downs[min(n + 4, len(downs) - 1)] + 3]: print("    " + l, flush=True)
            if gap and not MEASURE and not NORMAL:  # about a frame a value: two frames each would not keep up
                most_time = 1.5 * count * mid / 1000 + 1
                check(took + behind <= most_time, f"{b}: {key} on a slow page keeps up with the typing", f"{took + behind:.1f} s from the first key to the last value, at most {most_time:.1f} s")
            return wrong, shared, want

        def xdo(*args): subprocess.run(["xdotool", *map(str, args)], check=True)

        def screen(x, y):
            """Where a point of the page is on the X screen."""
            return p.evaluate("""([x, y]) => window.mozInnerScreenX !== undefined ? [Math.round(mozInnerScreenX + x), Math.round(mozInnerScreenY + y)]
                : [Math.round(screenX + (outerWidth - innerWidth) / 2 + x), Math.round(screenY + outerHeight - innerHeight + y)]""", [x, y])

        def slow(gap): p.evaluate(f"() => {{ window.__gap = {gap}; window.__shared = 0; window.__most = 0; window.__total = 0; }}")

        def rest(secs=4): time.sleep(secs); slow(0); time.sleep(1)

        def shared():
            n, most = p.evaluate("[window.__shared, window.__most]")  # one long frame can take a whole burst
            if n < 1 or most < 4: invalid(f"{n} frames had several keys, at most {most}: nothing proven")

        burst = ["key", "--delay", 15]

        def accents():
            """A keyboard with dead keys; the same keys in a plain text field first: they work there."""
            subprocess.run(["setxkbmap", "-layout", "us", "-variant", "intl"], check=True); time.sleep(0.5)
            plain = c.new_page(); plain.set_content("<input id=i autofocus>"); plain.bring_to_front(); plain.click("#i")
            xdo("key", "--delay", 60, "dead_circumflex", "e", "dead_diaeresis", "u"); time.sleep(0.5); made = plain.evaluate("i.value"); plain.close(); p.bring_to_front()
            if made != "êü": invalid(f"the test's keyboard has no dead keys: a plain text field got {made!r}")

        def dead_keys():
            """ê and ü with dead keys, first thing after Enter."""
            accents(); new_sheet(); run("selection.set", range="A1"); slow(200); want = {}
            keys = []
            for n in range(12):
                dead, letter, seen = (("dead_circumflex", "e", "ê"), ("dead_diaeresis", "u", "ü"))[n % 2]
                keys += [dead, letter, "t", "Return"]; want[f"A{n + 1}"] = seen + "t"
            xdo(*burst, *keys); time.sleep(4); shared(); rest(1); got = cells("A1:C20")
            if tally(f"{b} dead_keys", want, got)[1]:  # a letter gone altogether
                print("  every key and what came of it:", flush=True)
                for l in p.evaluate("window.__log"):
                    if l.split()[1] != "frame": print("    " + l, flush=True)
            if got != want and REPEAT == 1:  # whether it is the speed: the same, one key at a time on a page at its own pace
                new_sheet(); run("selection.set", range="A1"); p.evaluate("window.__log.length = 0"); xdo("key", "--delay", 250, *keys[:8]); time.sleep(1)
                print(f"  the same keys typed slowly, a quarter of a second apart: {cells('A1:C20')}", flush=True)
                for l in p.evaluate("window.__log"):
                    if "rame" not in l: print("    " + l, flush=True)

        def accent_inside():
            """ê as the second letter, at a calm typing speed on a page at its own pace: the cell has 250 ms to open."""
            accents(); new_sheet(); run("selection.set", range="A1")
            xdo("key", "--delay", 250, *["f", "dead_circumflex", "e", "t", "e", "Return"] * 5); time.sleep(1); got = cells("A1:C20")
            tally(f"{b} accent_inside", {f"A{n + 1}": "fête" for n in range(5)}, got)
            if REPEAT == 1 and (len(set(got.values())) != 1 or "fête" not in got.values()):
                for l in p.evaluate("window.__log"):
                    if l.split()[1] in ("keydown", "input", "focusin", "compositionstart"): print("    " + l, flush=True)

        def hidden_tab():
            """The tab is hidden while keys wait for their frame, and shown again."""
            new_sheet(); run("selection.set", range="A1"); slow(700)
            xdo(*burst, *[k for n in range(8) for k in ("w", str(n), "Return")])
            other = c.new_page(); other.bring_to_front(); time.sleep(0.2); real = p.evaluate("document.hidden")
            if not real:  # the test browser says "visible" to every tab: tell the page as its own tests do
                p.evaluate("() => { Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }); document.dispatchEvent(new Event('visibilitychange')); }")
            time.sleep(4)
            if not real: p.evaluate("() => { delete document.hidden; document.dispatchEvent(new Event('visibilitychange')); }")
            other.close(); p.bring_to_front(); time.sleep(1); shared(); rest(); got = cells("A1:C20")
            check(got == {f"A{n + 1}": f"w{n}" for n in range(8)}, f"{b}: the tab hidden in the middle of typing ({'really hidden' if real else 'told it is hidden'})", got)

        def arrows():
            """An arrow after each digit."""
            new_sheet(); run("selection.set", range="A1"); slow(200)
            xdo(*burst, *[k for n in range(18) for k in (str(n % 9 + 1), "Right")]); t0 = time.time()
            while time.time() - t0 < 40 and state().get("active") != "S1": time.sleep(0.2)
            took = time.time() - t0; shared(); rest(1); got = cells("A1:T3")
            check(got == {f"{chr(65 + n)}1": str(n % 9 + 1) for n in range(18)}, f"{b}: a digit and an arrow, 18 times", f"done {took:.1f} s after the last key, {got}")

        def click():
            """Type, click another cell, type."""
            new_sheet(); at = screen(640, 520)
            xdo("mousemove", *at, "click", 1); time.sleep(1); xdo("key", "--delay", 150, "m", "Return"); time.sleep(1)
            there = next((a for a, t in cells("A1:T60").items() if t == "m"), None)
            if not there: invalid("the click chose no cell")
            run("selection.set", range="A1"); slow(300)
            xdo(*burst, "1", "Return", "2", "Return", "3", "mousemove", *at, "click", 1, *burst, "z", "z", "Return", "y", "Return")
            time.sleep(3); shared(); rest(); got = cells("A1:T60"); below = there[0] + str(int(there[1:]) + 1)
            check(got == {"A1": "1", "A2": "2", "A3": "3", there: "zz", below: "y"}, f"{b}: type, click another cell, type", got)

        def drag():
            """A drag right after fast typing selects: Delete then empties more than one cell."""
            new_sheet(); a, z = screen(500, 420), screen(800, 520)
            run("selection.set", range="D5:T60"); full = 0
            for row in range(5, 40):
                for column in "DEFGHIJ": run("cell.set", cell=f"{column}{row}", input="f"); full += 1
            run("selection.set", range="A1"); slow(300)
            xdo(*burst, "1", "Return", "2", "Return", "3", "Return", "mousemove", *a, "mousedown", 1, "mousemove", (a[0] + z[0]) // 2, (a[1] + z[1]) // 2, "mousemove", *z, "mouseup", 1)
            time.sleep(3); shared(); xdo("key", "Delete"); rest(); got = cells("A1:T60"); left = sum(t == "f" for t in got.values())
            check([got.get(f"A{n}") for n in (1, 2, 3)] == ["1", "2", "3"] and full - left >= 4, f"{b}: a drag right after fast typing selects", f"emptied {full - left} of {full}")
            p.screenshot(path=os.path.join(s.shots, f"{b}-drag.png"))

        def held_paste():
            """Ctrl+V held: the pasting stops when the key is let go, and what is typed next is taken at once."""
            new_sheet(); run("cell.set", cell="A1", input="tea"); run("selection.set", range="A1")
            xdo("key", "ctrl+c"); time.sleep(1); run("selection.set", range="B1"); slow(300)
            p.evaluate("() => { window.__pastes = 0; document.addEventListener('paste', () => window.__pastes++, true); }")
            xdo("keydown", "ctrl", *["keydown", "v", "sleep", "0.03"] * 60, "keyup", "v", "keyup", "ctrl", *burst, "Right", "z", "Return")
            t0 = time.time()
            while time.time() - t0 < 60 and state().get("active") != "C2": time.sleep(0.2)
            took = time.time() - t0; pastes = p.evaluate("window.__pastes")
            if pastes < 20: invalid(f"held Ctrl+V made only {pastes} pastes")
            rest(1); got = cells("A1:E5")
            check(got == {"A1": "tea", "B1": "tea", "C1": "z"} and took < 5, f"{b}: Ctrl+V held on a slow page stops with the key", f"{pastes} pastes, done {took:.1f} s after the key was let go, {got}")

        if NORMAL:
            for gap, count in ((0, 1000), (33, 200), (50, 200), (100, 200), (200, 200)): case("Enter", 8, gap, count)
            case("Enter", 8, 0, 200, big=True)
            return
        if MEASURE:
            for key, rate, gap in (("Enter", 8, 0), ("Enter", 20, 0), ("Enter", 50, 0), ("Enter", 80, 0), ("Enter", 120, 0),
                                   ("Enter", 8, 100), ("Enter", 20, 100), ("Enter", 8, 250), ("Enter", 20, 250),
                                   ("Tab", 8, 0), ("Tab", 20, 0), ("Tab", 50, 0), ("Tab", 120, 0), ("Tab", 8, 100)): case(key, rate, gap, 200)
            return
        def fast(key, gap):
            wrong, several, want = case(key, 40, gap, 60)
            if gap and several < 20: invalid(f"only {several} frames had several keys: nothing proven")
            check(not wrong, f"{b}: {key}, {'many keys in one frame' if gap else 'the page is at its own pace'}: all 60 values are in their own cells", wrong[:8])
            p.screenshot(path=os.path.join(s.shots, f"{b}-{key}-{gap}.png"))
            # The comparison sees a wrong cell.
            run("cell.set", cell="A1", input="planted")
            if cells("A1:T5").get("A1") == want["A1"]: invalid("a wrong value was not noticed")

        for key in () if "fast" not in group else ("Tab",) if TAB else ("Enter", "Tab"):
            for gap in (150, 0): attempt(f"{b}: {key}, {'slow page' if gap else 'own pace'}", fast, key, gap)
        for f in (dead_keys, accent_inside, hidden_tab, arrows, click, drag, held_paste):
            if f.__name__ not in group: continue
            attempt(f"{b}: {f.__name__}", f)
            for undo in (["xdotool", "keyup", "ctrl", "keyup", "v", "mouseup", "1"], ["setxkbmap", "-layout", "us", "-variant", ""]): subprocess.run(undo)
            time.sleep(0.5)


for g in ((),) if MEASURE or NORMAL else (("fast",),) if TAB else (("dead_keys", "accent_inside"),) * REPEAT if REPEAT > 1 else GROUPS:
    g = tuple(c for c in g if not ONLY or c in ONLY)
    if not g and not (MEASURE or NORMAL): continue
    try: main(g)
    except Exception as e:  # the browser or the sign-in: the next group still runs
        INVALIDS.append(f"setup {g}"); print(f"INVALID: setup {g}: {type(e).__name__} {str(e)[:600]}", flush=True)
print("DONE fails:", FAILS, "invalid:", INVALIDS, "known (card 444):", KNOWNS, flush=True)
sys.exit(1 if FAILS else 3 if INVALIDS else 0)
