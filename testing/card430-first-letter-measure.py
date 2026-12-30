#!/usr/bin/env python3
"""Cards 430 and 710, measuring: letters typed fast in Sheets that land in the wrong cell, and an accent from a dead key that
is lost, above all as the first letter of a cell. Real keys from the X server (xdotool): the browser kit's own keys wait for
Chromium one by one and never share a frame.
Groups (none named = all; each gets a browser of its own, Firefox needs the memory):
  typing    "value Enter" 200 times at 5, 10 and 15 keys a second; then in bursts, at the page's own pace and with frames
            150 ms apart, so that several keys wait for one frame
  accents   fr, de, es and us-intl keyboards, the dead key by its place on the keyboard: an accent as the first letter, inside
            a word, and a letter with its own key; at 4 and 10 keys a second
  compose   Chromium only: the same accent as a composition without a keyboard (what an input method sends)
  guards    what must stay right: Ctrl+C, Ctrl+X, Ctrl+V (calm, and right after a value), Shift+Space, Space on a checkbox,
            arrows, F2, typing over a selection, Space in a word, Backspace, Delete, Ctrl+Z, Tab, Alt+Shift+5
  places    an accent in the formula bar, in a cell opened by F2 and by Enter, over a value; Chromium also Japanese, and text
            without any key, as a phone sends it
  moves     the selection moves before the text is finished: a click while an accent waits for its letter, a click on another
            cell right after letters, Enter and at once an accent, with slow frames; Chromium also half a Japanese word
  viewer    a sheet shared to look at takes no accent and no letter
Options:  n=200  values a case (at most 40 copies; accents a tenth of it, at least 5);  strict  exit 1 on any wrong value (after a repair);
  shim    the design's smallest experiment, on an unchanged build: the page script keeps the hidden text input focused while
          the cells have the keyboard, and hands over a finished accent as typed text. Compare with a run without it.
Every case ends in one line `CASE {json}`; a wrong value also prints what the browser did around it. Only means something on
a quiet machine: each case names the time between frames and the load.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-first-letter-measure.py [group ...]
Exit 0 measured, 3 when a case could not be judged (it says INVALID), 1 only with `strict`."""
import json, os, random, secrets, subprocess, sys, time
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
A = sys.argv[1:]
N = next((int(a[2:]) for a in A if a.startswith("n=")), 200)
C = min(40, N)  # copies a case
SHIM, STRICT = "shim" in A, "strict" in A
ALL = ("typing", "accents", "compose", "guards", "places", "moves", "viewer")
GROUPS = [g for g in ALL if g in A] or list(ALL)
UNKNOWN = [a for a in A if a not in ALL + ("shim", "strict") and not a.startswith("n=")]
if UNKNOWN: sys.exit(f"unknown: {UNKNOWN}")
B = os.environ.get("SBK_BROWSER") or "chromium"
LETTERS = "bcdfghkmnpqrstvwz"  # no word, date, number or formula comes of these
WRONG, INVALIDS = [], []

# Logs keys, text and focus with the element that has it; frames no closer together than __gap ms; keys per frame.
PAGE = r"""(() => {
 const who = () => { const a = document.activeElement; return a ? a.tagName.toLowerCase() : '-'; };
 window.__log = []; window.__downs = []; window.__copied = 0; window.__pasted = []; window.__times = [];
 window.__gap = 0; window.__keys = 0; window.__shared = 0; window.__most = 0;
 const note = w => window.__log.push(performance.now().toFixed(1) + ' ' + w);
 for (const t of ['keydown', 'compositionstart', 'input', 'compositionend', 'focusin'])
   window.addEventListener(t, e => note(t + ' ' + (e.key || e.data || '') + (e.isComposing ? ' composing' : '') + (e.isTrusted ? '' : ' (shim)') + ' @' + who()), true);
 window.addEventListener('keydown', e => { if (e.isTrusted) { window.__downs.push(e.timeStamp); window.__keys++; } }, true);
 for (const t of ['copy', 'cut']) window.addEventListener(t, e => { if (e.isTrusted) window.__copied++; }, true);
 window.addEventListener('paste', e => window.__pasted.push(e.clipboardData.getData('text/plain').trim()), true);
 const raf = window.requestAnimationFrame.bind(window), caf = window.cancelAnimationFrame.bind(window), asked = new Map(); let number = 0, last = 0;
 window.cancelAnimationFrame = n => { const a = asked.get(n); if (a) { clearTimeout(a.wait); if (a.frame) caf(a.frame); asked.delete(n); } };
 window.requestAnimationFrame = f => { const n = ++number, a = {}; asked.set(n, a);
   const go = () => a.frame = raf(t => { asked.delete(n); last = performance.now(); if (window.__keys > 1) window.__shared++;
     window.__most = Math.max(window.__most, window.__keys); window.__keys = 0; note('FRAME'); f(t); });
   const left = window.__gap - (performance.now() - last); if (left > 1) a.wait = setTimeout(go, left); else go(); return n; };
 let seen = 0; const probe = t => { if (seen) window.__times.push(t - seen); seen = t; raf(probe); }; raf(probe); })();"""

# The experiment. The drawing library's hidden input is the canvas's next sibling; it gives the focus back to the canvas
# after every frame in which no text box is drawn, and empties the input then. Here the focus stays, the input is not
# emptied while an accent is being made, and the finished accent goes in as typed text (`insertText`), which it takes anywhere.
SHIM_JS = r"""(() => {
 const agent = () => document.querySelector('canvas + input'), H = HTMLElement.prototype, blur = H.blur, focus = H.focus;
 H.blur = function () { if (this !== agent()) blur.call(this); };
 H.focus = function (o) { const a = this.tagName === 'CANVAS' && agent(); focus.call(a || this, o); };
 const V = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value');
 let making = false, emptied = false, before = '';
 Object.defineProperty(HTMLInputElement.prototype, 'value', { ...V, set(v) {
   if (making && v === '' && this === agent()) emptied = true; else V.set.call(this, v); } });
 const ours = e => e.isTrusted && e.target === agent();
 window.addEventListener('compositionstart', e => { if (!ours(e)) return; making = true; emptied = false; before = V.get.call(e.target); e.stopImmediatePropagation(); }, true);
 window.addEventListener('input', e => { if (ours(e) && making) e.stopImmediatePropagation(); }, true);
 // Chromium marks its own compositionend as not trusted (seen 30 December 2026), so only the element counts here.
 window.addEventListener('compositionend', e => { if (e.target !== agent() || !making) return; making = false; e.stopImmediatePropagation();
   // Emptied meanwhile: the library remembers nothing of what stood before, so only the new text goes in.
   if (emptied) V.set.call(e.target, V.get.call(e.target).slice(before.length));
   e.target.dispatchEvent(new InputEvent('input', { inputType: 'insertText', data: e.data, bubbles: true })); }, true); })();"""

# Keyboards: the dead key by its key code, so that xdotool never puts a missing sign on a spare key.
# word: (keys, what a plain text field makes of them)
KEYBOARDS = {
    "fr": [("first", ["34", "e", "t", "a"], "êta"), ("inside", ["f", "34", "e", "t", "e"], "fête"), ("first2", ["shift+34", "u", "b"], "üb"), ("own_key", ["eacute", "g", "o"], "égo")],
    "de": [("first", ["21", "e", "l", "a", "n"], "élan"), ("inside", ["r", "49", "o", "l", "e"], "rôle"), ("own_key", ["f", "udiaeresis", "r"], "für"), ("own_first", ["udiaeresis", "b"], "üb")],
    "es": [("first", ["48", "e", "s", "a"], "ésa"), ("inside", ["m", "48", "a", "s"], "más"), ("first2", ["shift+48", "u", "b"], "üb"), ("own_key", ["ntilde", "u"], "ñu")],
    "us -variant intl": [("first", ["shift+15", "e", "t", "a"], "êta"), ("inside", ["f", "shift+48", "u", "r"], "für")],
}


class Invalid(Exception): pass


def xdo(*a): subprocess.run(["xdotool", *map(str, a)], check=True)


def at_speed(keys, rate):
    """One key at a time, `rate` a second, each gap 25% up or down, as a person does."""
    due = time.monotonic()
    for k in keys:
        time.sleep(max(0, due - time.monotonic())); xdo("key", "--delay", 0, k)
        due += random.uniform(0.75, 1.25) / rate


def main(group):
    with session(browser=B, verify_theme=False) as s:
        c, p = s.ctx, s.page
        p.add_init_script(PAGE)
        if SHIM: p.add_init_script(SHIM_JS)

        def state(): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}

        def run(name, **params):
            r = json.loads(p.evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(params)}))"))
            if "err" in r: raise Invalid(f"command {name}: {r}")

        def new_sheet():
            r = c.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c430'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: raise Invalid(f"new sheet: {r.status}")
            fid = r.json()["id"]; s.goto(f"/?file={fid}&test", page=p); end = time.time() + 90
            while state().get("fileId") != fid:
                if time.time() > end: raise Invalid("the sheet did not open")
                time.sleep(0.3)
            p.bring_to_front(); p.mouse.click(600, 500); time.sleep(0.7)
            run("selection.set", range="A1"); time.sleep(0.3)
            has = p.evaluate("document.activeElement.tagName")
            if has != "INPUT" and (SHIM or STRICT): raise Invalid(f"the cells have the keyboard and the page's focus is on {has}")
            if has not in ("INPUT", "CANVAS"): raise Invalid(f"the page's focus is on {has}")
            p.evaluate("() => { __log.length = 0; __downs.length = 0; __times.length = 0; __pasted.length = 0; __copied = 0; __shared = 0; __most = 0; }")

        def settle(count, calm=0.8):
            """Until every key arrived and nothing changed any more."""
            end = time.time() + 60; same, since = None, time.time()
            while time.time() < end:
                st = state(); now = (p.evaluate("__downs.length"), st.get("active"), json.dumps(st.get("typing")))
                if now != same: same, since = now, time.time()
                elif time.time() - since > calm: break
                time.sleep(0.1)
            else: raise Invalid("the page did not come to rest within 60 s")
            if count is not None and same[0] != count: raise Invalid(f"{count} keys sent, {same[0]} arrived in the page")

        def cells(rng="A1:F210"):
            run("selection.set", range=rng)
            return {a: t for a, t in state().get("cells") or [] if t}

        def report(case, want, got, starts=None, **more):
            """want: {cell: text}. `starts`: the number of the first key of each value."""
            wrong = [a for a in want if got.get(a) != want[a]]; stray = {a: t for a, t in got.items() if a not in want}
            old = str.maketrans("êüéôáñ", "eueoan"); t = sorted(p.evaluate("__times"))
            gaps = p.evaluate("__downs.length > 1 ? (__downs.at(-1) - __downs[0]) / (__downs.length - 1) : 0")
            shared, most = p.evaluate("[__shared, __most]")
            d = {"browser": B, "shim": SHIM, "case": case, "of": len(want), "wrong": len(wrong), "stray": len(stray),
                 "accent_only": sum((got.get(a) or "") == want[a].translate(old) for a in wrong),
                 "letters_missing": sum(map(len, want.values())) - sum(map(len, got.values())),
                 "eg": [f"{a}: typed {want[a]}, shown {got.get(a)}" for a in wrong[:4]] + [f"{a}: nothing typed, shown {t_}" for a, t_ in list(stray.items())[:3]],
                 "keys_a_second": round(1000 / gaps, 1) if gaps else 0, "frames_with_several_keys": shared, "most_keys_in_a_frame": most,
                 "frame_ms": [round(t[len(t) // 2], 1), round(t[int(len(t) * 0.95)], 1)] if t else [], "load1": float(open("/proc/loadavg").read().split()[0]), **more}
            print("CASE " + json.dumps(d, ensure_ascii=False), flush=True)
            if wrong or stray: WRONG.append(case)
            if starts:
                log = p.evaluate("__log"); downs = [i for i, l in enumerate(log) if l.split()[1] == "keydown" and "(shim)" not in l]
                for a in wrong[:2]:
                    n = list(want).index(a); lo, hi = starts[n], starts[n + 1] if n + 1 < len(starts) else len(downs)
                    print(f"  around {a} (typed {want[a]}, shown {got.get(a)}):", flush=True)
                    for l in log[downs[max(0, lo - 1)]:(downs[hi] if hi < len(downs) else len(log))][:60]: print("    " + l, flush=True)
            return wrong

        def attempt(name, f, *a):
            try: f(name, *a)
            except Exception as e:  # also a browser error: the case could not be judged
                INVALIDS.append(name); print(f"INVALID {name}: {type(e).__name__} {str(e)[:400]}", flush=True)
            finally:
                try: p.evaluate("() => { __gap = 0; }")
                except Exception: pass

        # ---- typing
        def values(n):
            seen = {}
            while len(seen) < n: seen["".join(random.sample(LETTERS, 4))] = 1
            return list(seen)

        def typing(name, rate, gap=0):
            new_sheet(); vals = values(N); p.evaluate(f"() => {{ __gap = {gap}; }}")
            if rate: at_speed([k for v in vals for k in (*v, "Return")], rate); settle(5 * N)
            else:  # ten values at once, then rest: the queue never grows into minutes
                for i in range(0, N, 10):
                    xdo("key", "--delay", 12, *[k for v in vals[i:i + 10] for k in (*v, "Return")]); settle(5 * min(N, i + 10), 0.5)
                if gap and p.evaluate("__most") < 4: raise Invalid("keys never shared a frame: nothing proven")
            want = {f"A{i + 1}": v for i, v in enumerate(vals)}
            report(name, want, cells(), [5 * i for i in range(N)])

        # ---- accents
        def keyboard(layout): subprocess.run(["setxkbmap", "-layout", *layout.split()], check=True); time.sleep(1)

        def accents(name, layout, rate):
            keyboard(layout)
            try:
                plain = c.new_page(); plain.set_content("<input id=i autofocus>"); plain.bring_to_front(); plain.click("#i")
                for kind, keys, text in KEYBOARDS[layout]:  # the same keys in a plain text field: there they work
                    plain.evaluate("i.value = ''"); at_speed(keys, 8); time.sleep(0.4); made = plain.evaluate("i.value")
                    if made != text: plain.close(); raise Invalid(f"keyboard {layout}: a plain text field got {made!r} for {text!r}")
                plain.close(); reps = max(5, N // 10)
                for kind, keys, text in KEYBOARDS[layout]:
                    new_sheet(); at_speed([k for _ in range(reps) for k in (*keys, "Return")], rate); settle(None)
                    # A key such as shift+34 is two key presses in the page.
                    each = sum(1 + k.count("+") for k in keys) + 1
                    report(f"{name} {kind}", {f"A{i + 1}": text for i in range(reps)}, cells(), [each * i for i in range(reps)])
            finally: keyboard("us")

        def compose(name):
            if B != "chromium": print(f"SKIPPED {name}: only Chromium lets a script make a composition", flush=True); return
            cdp = c.new_cdp_session(p)
            for kind, lead, text in (("first", "", "êta"), ("inside", "f", "fêta")):
                new_sheet()
                for _ in range(20):
                    if lead: xdo("key", lead)
                    cdp.send("Input.imeSetComposition", {"text": "^", "selectionStart": 1, "selectionEnd": 1}); time.sleep(0.12)
                    cdp.send("Input.insertText", {"text": "ê"}); time.sleep(0.12); at_speed(["t", "a", "Return"], 10); time.sleep(0.1)
                settle(None); report(f"{name} {kind}", {f"A{i + 1}": text for i in range(20)}, cells())

        # ---- guards
        def fill(vals):
            for a, v in vals.items(): run("cell.set", cell=a, input=v)

        def copy_calm(name, cut):
            """One value at a time: copied or cut, pasted one to the right."""
            new_sheet(); vals = values(C); fill({f"A{i + 1}": v for i, v in enumerate(vals)})
            for i in range(C):
                run("selection.set", range=f"A{i + 1}"); time.sleep(0.05)
                xdo("key", "ctrl+x" if cut else "ctrl+c"); time.sleep(0.25); xdo("key", "Right"); time.sleep(0.05); xdo("key", "ctrl+v"); time.sleep(0.25)
            settle(None); events, pasted = p.evaluate("[__copied, __pasted]")
            want = {**({} if cut else {f"A{i + 1}": v for i, v in enumerate(vals)}), **{f"B{i + 1}": v for i, v in enumerate(vals)}}
            report(name, want, cells(), copy_events=events, paste_events=len(pasted), clipboard_wrong=sum(a != b for a, b in zip(pasted, vals)) if len(pasted) == C else None)

        def copy_soon(name, rate):
            """value Enter Up Ctrl+C Right Ctrl+V: what the first repair broke. On 22 December this was wrong without it too."""
            new_sheet(); vals = values(C)
            for v in vals:
                keys = [*v, "Return", "Up", "ctrl+c", "Right", "ctrl+v", "Left", "Down"]
                at_speed(keys, rate) if rate else xdo("key", "--delay", 15, *keys)
            settle(None); events, pasted = p.evaluate("[__copied, __pasted]")
            want = {f"{col}{i + 1}": v for i, v in enumerate(vals) for col in "AB"}
            report(name, want, cells(), copy_events=events, paste_events=len(pasted), clipboard_wrong=sum(a != b for a, b in zip(pasted, vals)) if len(pasted) == C else None)

        def keys_case(name, before, start, keys, want, active=None, selection=None, rate=8):
            new_sheet(); fill(before); run("selection.set", range=start); time.sleep(0.2)
            at_speed(keys, rate); settle(None); st = state()
            here = {"active": st.get("active"), "selection": st.get("selection"), "open": bool(st.get("typing")), "typing": st.get("typing")}
            ok = (active in (None, here["active"])) and (selection is None or (here["selection"] or "").startswith(selection)) and not here["open"]
            if not ok: WRONG.append(name)
            if here["open"]: xdo("key", "Escape"); time.sleep(0.3)
            report(name, want, cells(), at_the_end=here, place_right=ok)

        # ---- places, moves, viewer
        def middle(cell):
            run("selection.set", range=cell); time.sleep(0.2); return state()["activeXY"]

        def with_french(f):
            def go(name, *a):
                keyboard("fr")
                try: f(name, *a)
                finally: keyboard("us")
            return go

        CIRC = ["34", "e"]  # ^ and e on a French keyboard

        @with_french
        def place(name, before, first, keys, want):
            new_sheet(); fill(before); run("selection.set", range="A1"); time.sleep(0.2); first()
            time.sleep(0.4); at_speed(keys, 8); settle(None); report(name, want, cells("A1:D6"))

        def bar():
            x0, y0, x1, y1 = state()["formulaBar"]; p.mouse.click(x0 + 60, (y0 + y1) / 2)

        def composed(name, before, places, parts, end, want):
            """Chromium: `parts` one after the other as text being composed, then `end` as the finished text."""
            if B != "chromium": print(f"SKIPPED {name}: only Chromium lets a script make a composition", flush=True); return
            cdp = c.new_cdp_session(p); new_sheet(); fill(before); run("selection.set", range="A1"); time.sleep(0.2)
            if places: places(); time.sleep(0.4)
            for t in parts: cdp.send("Input.imeSetComposition", {"text": t, "selectionStart": len(t), "selectionEnd": len(t)}); time.sleep(0.12)
            cdp.send("Input.insertText", {"text": end}); time.sleep(0.15); xdo("key", "Return"); settle(None); report(name, want, cells("A1:D6"))

        @with_french
        def click_waiting(name):
            """The dead key, a click on another cell, letters: the letters go there, and the waiting accent nowhere."""
            new_sheet(); x, y = middle("C4"); run("selection.set", range="A1"); time.sleep(0.2)
            xdo("key", "34"); time.sleep(0.2); p.mouse.click(x, y); time.sleep(0.2); at_speed(["t", "a", "Return"], 8); settle(None); report(name, {"C4": "ta"}, cells("A1:D6"))

        def click_soon(name, gap):
            """Letters and at once a click on another cell, then letters there (card 430)."""
            new_sheet(); spots = {}
            for i in range(8): spots[i] = middle(f"C{2 * i + 1}")
            want = {}; run("selection.set", range="A1"); time.sleep(0.3); p.evaluate(f"() => {{ __gap = {gap}; }}")
            xdo("key", "--delay", 12, *"start"); want["A1"] = "start"
            for i, (x, y) in spots.items():
                p.mouse.click(x, y); w = "".join(random.sample(LETTERS, 4)); xdo("key", "--delay", 12, *w); want[f"C{2 * i + 1}"] = w; time.sleep(0.05)
                if gap: time.sleep(0.25)
            xdo("key", "Return"); settle(None); report(name, want, cells("A1:D20"))

        @with_french
        def enter_accent(name, gap):
            """Several cells in bursts: the accent begins before the frame that closes the cell above."""
            new_sheet(); p.evaluate(f"() => {{ __gap = {gap}; }}")
            for i in range(10): xdo("key", "--delay", 12, *CIRC, "t", "b", "Return", *CIRC, "s", "Return"); settle(None, 0.5)
            report(name, {f"A{i + 1}": "ês" if i % 2 else "êtb" for i in range(20)}, cells("A1:D30"))

        def half_word(name):
            """A Japanese word not finished yet, and a click on another cell: it stays in the cell it began in, once."""
            if B != "chromium": print(f"SKIPPED {name}: only Chromium lets a script make a composition", flush=True); return
            cdp = c.new_cdp_session(p); new_sheet(); x, y = middle("C4"); run("selection.set", range="A1"); time.sleep(0.2)
            cdp.send("Input.imeSetComposition", {"text": "にほ", "selectionStart": 2, "selectionEnd": 2}); time.sleep(0.2)
            p.mouse.click(x, y); time.sleep(0.3); at_speed(["x", "y", "Return"], 8); settle(None)
            report(name, {"A1": "にほ", "C4": "xy"}, cells("A1:D6"))

        @with_french
        def viewer(name):
            own = s.owner_ctx(); r = own.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique('c710'))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: raise Invalid(f"new sheet: {r.status}")
            fid = r.json()["id"]; r = own.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"people": {s.user: "view"}}), headers={"Content-Type": "application/json"})
            if not r.ok: raise Invalid(f"sharing: {r.status} {r.text()[:200]}")
            s.goto(f"/?file={fid}&test", page=p); end = time.time() + 90
            while state().get("fileId") != fid:
                if time.time() > end: raise Invalid("the sheet did not open")
                time.sleep(0.3)
            p.bring_to_front(); p.mouse.click(600, 500); time.sleep(1)
            at_speed([*CIRC, "t", "a", "Return", "x", "Return"], 8); settle(None); report(name, {}, cells("A1:F40"), focus=p.evaluate("document.activeElement.tagName"))
            own.close()

        # ---- which
        if group == "places":
            attempt("accent in the formula bar", place, {}, bar, [*CIRC, "t", "Return"], {"A1": "êt"})
            attempt("accent in a cell opened by F2", place, {"A1": "go"}, lambda: xdo("key", "F2"), [*CIRC, "t", "Return"], {"A1": "goêt"})
            attempt("accent over a value", place, {"A1": "go"}, lambda: None, [*CIRC, "t", "Return"], {"A1": "êt"})
            attempt("two accents in a row", place, {}, lambda: None, [*CIRC, *CIRC, "Return", "34", "o", "Return"], {"A1": "êê", "A2": "ô"})  # another letter: Sheets would complete ê to êê
            attempt("the accent sign itself", place, {}, lambda: None, ["34", "space", "x", "Return"], {"A1": "^x"})
            attempt("an accent given up with Escape", place, {}, lambda: None, ["34", "Escape", "Down", "x", "Return"], {"A2": "x"})
            attempt("Japanese, first letter", composed, {}, None, ["に", "にほ", "にほん"], "日本", {"A1": "日本"})
            attempt("Japanese, over a value", composed, {"A1": "go"}, None, ["に", "にほん"], "日本", {"A1": "日本"})
            attempt("Japanese, formula bar", composed, {}, bar, ["に", "にほん"], "日本", {"A1": "日本"})
            attempt("Japanese, open cell", composed, {"A1": "go"}, lambda: xdo("key", "F2"), ["に", "にほん"], "日本", {"A1": "go日本"})
            attempt("text without a key, as from a phone", composed, {}, None, [], "ça va", {"A1": "ça va"})
        if group == "moves":
            attempt("a click while an accent waits", click_waiting)
            attempt("letters and at once a click", click_soon, 0); attempt("letters and at once a click, frames 150 ms", click_soon, 150)
            attempt("Enter and at once an accent", enter_accent, 0); attempt("Enter and at once an accent, frames 150 ms", enter_accent, 150)
            attempt("half a Japanese word and a click", half_word)
        if group == "viewer": attempt("a sheet to look at", viewer)
        if group == "typing":
            for rate in (5, 10, 15): attempt(f"typing {rate}/s", typing, rate)
            attempt("typing burst", typing, 0); attempt("typing burst, frames 150 ms", typing, 0, 150)
        if group == "accents":
            for layout in KEYBOARDS:
                for rate in (4, 10): attempt(f"accents {layout.split()[0]} {rate}/s", accents, layout, rate)
        if group == "compose": attempt("compose", compose)
        if group == "guards":
            attempt("Ctrl+C calm", copy_calm, False); attempt("Ctrl+X calm", copy_calm, True)
            for rate in (8, 10, 15): attempt(f"Ctrl+C right after a value, {rate}/s", copy_soon, rate)
            attempt("Ctrl+C right after a value, burst", copy_soon, 0)
            six = {"A1": "one", "B1": "two", "A2": "three", "B2": "four", "A3": "five", "B3": "six"}
            attempt("Shift+Space selects the row", keys_case, six, "B2", ["shift+space"], six, "B2", "2:2")
            attempt("Shift+Space, then a letter", keys_case, six, "B2", ["shift+space", "x", "Return"], {**six, "B2": "x"})
            attempt("arrows", keys_case, six, "A1", ["Right", "Down", "Left", "Down", "Right"], six, "B3", "B3")
            digits = [str(i % 9 + 1) for i in range(5)]
            attempt("a digit and an arrow", keys_case, {}, "A1", [k for d in digits for k in (d, "Right")], {f"{'ABCDE'[i]}1": d for i, d in enumerate(digits)}, "F1")
            attempt("F2", keys_case, six, "A1", ["F2", "x", "Return"], {**six, "A1": "onex"}, "A2")
            attempt("typing over a selection", keys_case, six, "A1:B2", ["x", "y", "Return"], {**six, "A1": "xy"})
            attempt("Space and Backspace in a value", keys_case, {}, "A1", ["x", "space", "y", "z", "BackSpace", "Return"], {"A1": "x y"}, "A2")

            attempt("Delete", keys_case, six, "A1", ["Delete", "Down", "BackSpace"], {a: v for a, v in six.items() if a not in ("A1", "A2")}, "A2")
            attempt("Ctrl+Z after a value", keys_case, six, "A1", ["x", "y", "Return", "ctrl+z"], six)
            attempt("Tab and Enter", keys_case, {}, "A1", ["x", "Tab", "y", "Return", "z", "Return"], {"A1": "x", "B1": "y", "A2": "z"}, "A3")
            attempt("Escape", keys_case, six, "A1", ["x", "y", "Escape", "Down"], six, "A2")
            attempt("Ctrl+B and a letter", keys_case, six, "A1", ["ctrl+b", "x", "Return"], {**six, "A1": "x"}, "A2")
            attempt("Alt+Shift+5 and a letter", keys_case, six, "A1", ["alt+shift+5", "Down", "x", "Return"], {**six, "A2": "x"}, "A3")

            def struck(name):
                """Alt+Shift+5 strikes the text through, and types nothing."""
                new_sheet(); fill({"A1": "one"}); run("selection.set", range="A1"); time.sleep(0.2)
                xdo("key", "alt+shift+5"); settle(None); st = state(); strike = "true" in json.dumps((st.get("cell") or st).get("strike"))
                if not strike or st.get("typing"): WRONG.append(name)
                report(name, {"A1": "one"}, cells("A1:B2"), strike=strike, typing=st.get("typing"))
            attempt("Alt+Shift+5 strikes through", struck)

            def checkbox(name):
                """Space on a checkbox ticks it, and opens nothing."""
                new_sheet(); run("selection.set", range="A1"); run("insert.checkbox"); time.sleep(0.3); was = cells("A1:B2")
                run("selection.set", range="A1"); time.sleep(0.2); xdo("key", "space"); settle(None); typing_ = state().get("typing"); open_ = bool(typing_)
                if open_: xdo("key", "Escape"); time.sleep(0.3)
                if set(was) != {"A1"} or was["A1"].upper() != "FALSE": raise Invalid(f"no empty checkbox to begin with: {was}")
                if open_: WRONG.append(name)
                report(name, {"A1": "TRUE"}, cells("A1:B2"), cell_opened=open_, typing=typing_)
            attempt("Space on a checkbox", checkbox)

            def seen(name):
                """The comparison notices a wrong cell."""
                new_sheet(); fill({"A1": "planted"}); before = len(WRONG)
                if not report(name, {"A1": "typed"}, cells("A1:B2")): raise Invalid("a wrong value was not noticed")
                del WRONG[before:]
            attempt("control: a planted wrong value (must be wrong=1)", seen)


for g in GROUPS:
    try: main(g)
    except Exception as e:  # the browser or the sign-in: the next group still runs
        INVALIDS.append(f"setup {g}"); print(f"INVALID setup {g}: {type(e).__name__} {str(e)[:400]}", flush=True)
print(f"DONE browser={B} shim={SHIM} cases with something wrong: {WRONG} invalid: {INVALIDS}", flush=True)
sys.exit(3 if INVALIDS else 1 if STRICT and WRONG else 0)
