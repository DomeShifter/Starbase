#!/usr/bin/env python3
"""Card 430: what Sheets, Docs and Slides copy or cut is really on the computer's clipboard, by key and from the Edit menu,
on a secure page and on a plain http one; and when the clipboard refuses, a message says so and Undo brings cut text back.
Real keyboard and mouse (xdotool). The clipboard is read by pasting into a page that is not Starbase's; another text was
put there first, so a copy that did nothing shows as OLD.
Args: secure, http (both)   sheets, docs, slides, cuts, drive (all)   works, refused (both)
cuts = in Slides, Ctrl+X, Shift+Delete and the menu on a slide in the list, a shape, a picture and table cells: exactly that
goes, once; Ctrl+V brings it back; one Undo too.
Secure = http://localhost, which browsers treat like https. http = this machine's own address, where the browser gives the
page no clipboard of its own (checked).
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-copy-says-input.py [args]
Exit 1 on a FAIL, 3 when a case itself was broken."""
import json, os, secrets, socket, subprocess, sys, time
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
A = sys.argv[1:]
pick = lambda *all_: [a for a in all_ if a in A] or list(all_)
ORIGINS, APPS, HOW = pick("secure", "http"), pick("sheets", "docs", "slides", "cuts", "drive"), pick("works", "refused")
HOOK = {"sheets": "starsheets", "docs": "stardocs", "slides": "starslides", "cuts": "starslides", "drive": "starsheets"}
COPY, CUT, CUT_TEXT = "Couldn't copy, press Ctrl+C again", "Couldn't cut, press Ctrl+X again", "Couldn't cut. Undo brings the text back"
THUMB1, THUMB2, MIDDLE = (130, 185), (130, 315), (631, 280)  # slides 1 and 2 in the list, and the middle of what is put on a slide
ONLY = next((a[5:] for a in A if a.startswith("only=")), "")  # cuts: only the cases with this in their name
FAILS, INVALIDS, N = [], [], 0
# A clipboard that refuses, while window.__refuse is on: the browser's own way, and what a page puts in a copy event.
PAGE = r"""(() => { window.__refuse = false; window.__refused = 0; const no = () => { window.__refused++; };
 const sd = DataTransfer.prototype.setData; DataTransfer.prototype.setData = function (...a) { if (window.__refuse) { no(); throw new DOMException('refused', 'NotAllowedError'); } return sd.apply(this, a); };
 const c = navigator.clipboard; if (c) for (const k of ['write', 'writeText']) { const f = c[k].bind(c); Object.defineProperty(c, k, { configurable: true, value: (...a) => window.__refuse ? (no(), Promise.reject(new DOMException('refused', 'NotAllowedError'))) : f(...a) }); } })();"""


class Invalid(Exception): pass


def xdo(*a): subprocess.run(["xdotool", *map(str, a)], check=True)


def keys(*k): xdo("key", "--delay", 60, *k); time.sleep(0.5)


def own_address():
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try: s.connect(("10.255.255.255", 1)); return s.getsockname()[0]
    finally: s.close()


def check(ok, what, d=""):
    global N
    N += 1; print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:300], flush=True)
    if not ok: FAILS.append(what)


PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg=="
NAMES = ["ONE", "TWO", "THREE"]


def cuts(s, p, js, state, click, menu, clipboard, put_old, tag):
    """Slides: what one cut takes away. A new deck of three slides each time; the slide or thing is clicked with the mouse."""
    def run(cmd, **a):
        r = js(f"run({json.dumps(cmd)},{json.dumps(a)})")
        if "err" in r: raise Invalid(f"{cmd}: {r}")
        return r.get("ok")

    def slides():
        """The titles in the deck, in order."""
        got = []
        for i in range(state()["slides"]):
            run("slide.go", index=i); dump = state()["shapeDump"]; got.append(next((n for n in NAMES if n in dump), "?"))
        return got

    def deck():
        old = state()["slides"]
        for k, n in enumerate(NAMES): run("slide.new", at=old + k); run("slide.go", index=old + k); run("insert.textBox", rect=[100, 300, 300, 40], text=n)
        run("slide.selectSlides", indices=list(range(old))); run("slide.delete"); run("slide.go", index=0)
        if slides() != NAMES: raise Invalid(f"the deck is {slides()}")
        run("slide.go", index=0); time.sleep(0.5)

    shot = lambda n: p.screenshot(path=os.path.join(s.shots, f"{tag}-{n}.png".replace(" ", "-").replace(":", "")))
    press = {"Ctrl+X": lambda: keys("ctrl+x"), "Shift+Delete": lambda: keys("shift+Delete"), "menu Cut": lambda: menu("Cut")}

    def slide(way):
        deck(); click(*THUMB2); time.sleep(0.4)
        if state()["current"] != 1: shot("thumb"); raise Invalid(f"slide 2 was not clicked: {state()['current']}")
        put_old(); shot(f"slide-{way}-before"); press[way](); time.sleep(0.8); shot(f"slide-{way}-after"); got = slides()
        check(got == ["ONE", "THREE"], f"{tag}: {way} on slide 2 of 3 takes only that slide", got)
        clip = clipboard(); check(clip != "OLD", f"{tag}: {way} on a slide: the older text is not on the clipboard", repr(clip))
        run("slide.go", index=0); click(*THUMB1); keys("ctrl+v"); time.sleep(0.8); got = slides()
        check(sorted(got) == sorted(NAMES), f"{tag}: Ctrl+V after {way} brings the slide back", got)
        deck(); click(*THUMB2); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); got = slides()
        check(got == NAMES, f"{tag}: one Undo after {way} on a slide", got)

    def thing(kind, way):
        """A shape or a picture on slide 1, whose slide was clicked in the list before."""
        def put():
            deck(); click(*THUMB1)
            if kind == "shape": run("shape.insert", preset="star5", rect=[300, 60, 100, 60])
            else: run("insert.picture", name="p.png", data=PNG, rect=[300, 60, 100, 60])
            time.sleep(0.6)
        put(); n = state()["shapeCount"]; put_old(); shot(f"{kind}-{way}-before"); press[way](); time.sleep(0.8); shot(f"{kind}-{way}-after")
        now = state(); check((now["slides"], now["shapeCount"]) == (3, n - 1), f"{tag}: {way} on a {kind} takes only the {kind}", f"slides {now['slides']}, things {n} -> {now['shapeCount']}")
        clip = clipboard(); check(clip in ("", "\u2060"), f"{tag}: {way} on a {kind}: the older text is not on the clipboard", repr(clip))
        keys("ctrl+v"); time.sleep(0.8); now = state()
        check((now["slides"], now["shapeCount"]) == (3, n), f"{tag}: Ctrl+V after {way} brings the {kind} back", f"slides {now['slides']}, things {now['shapeCount']} of {n}")
        put(); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); now = state()
        check((now["slides"], now["shapeCount"]) == (3, n), f"{tag}: one Undo after {way} on a {kind}", f"slides {now['slides']}, things {now['shapeCount']} of {n}")

    def copy_menu(kind):
        """The menu's Copy of a thing without text, then Ctrl+V."""
        deck()
        if kind == "shape": run("shape.insert", preset="star5", rect=[300, 60, 100, 60])
        else: run("insert.picture", name="p.png", data=PNG, rect=[300, 60, 100, 60])
        time.sleep(0.6); n = state()["shapeCount"]; put_old(); menu("Copy"); time.sleep(0.5); clip = clipboard()
        check(clip in ("\u2060",), f"{tag}: menu Copy of a {kind} puts the mark on the clipboard", repr(clip))
        keys("ctrl+v"); time.sleep(0.8); check(state()["shapeCount"] == n + 1, f"{tag}: Ctrl+V after menu Copy of a {kind}", f"{n} -> {state()['shapeCount']}")

    def twice(kind):
        """Ctrl+C and then Ctrl+V: one more, not two."""
        deck(); click(*THUMB1)
        if kind == "shape": run("shape.insert", preset="star5", rect=[300, 60, 100, 60]); time.sleep(0.6)
        before = state(); put_old(); keys("ctrl+c"); keys("ctrl+v"); time.sleep(0.8); now = state(); k = "slides" if kind == "slide" else "shapeCount"
        check(now[k] == before[k] + 1, f"{tag}: Ctrl+C, Ctrl+V of a {kind} gives one more", f"{before[k]} -> {now[k]}")

    def cells(way):
        deck(); click(*THUMB1); r = run("insert.table", rows=2, cols=2, rect=[100, 60, 500, 90]); i = (r or {}).get("id")
        for k, w in enumerate(["aa", "bb", "cc", "dd"]):
            run("text.edit", **({"id": i} if i else {}), cell=[k // 2, k % 2]); run("text.insert", text=w)
        run("text.exit"); run("table.selectCells", **{"from": [0, 0], "to": [0, 1]}); time.sleep(0.4)
        put_old(); shot(f"cells-{way}-before"); press[way](); time.sleep(0.8); shot(f"cells-{way}-after"); now = state(); dump = now["shapeDump"]
        check(now["slides"] == 3 and "aa" not in dump and "dd" in dump, f"{tag}: {way} on table cells empties only them", f"slides {now['slides']}")
        clip = clipboard(); check(clip.split() == ["aa", "bb"], f"{tag}: {way} on table cells puts their text on the clipboard", repr(clip))
        keys("ctrl+z"); time.sleep(0.5); check("aa" in state()["shapeDump"], f"{tag}: one Undo after {way} on table cells", "")

    jobs = [(f"slide {w}", lambda w=w: slide(w)) for w in press] + [(f"{k} {w}", lambda k=k, w=w: thing(k, w)) for k in ("shape", "picture") for w in press]
    jobs += [(f"cells {w}", lambda w=w: cells(w)) for w in press] + [(f"copy menu {k}", lambda k=k: copy_menu(k)) for k in ("shape", "picture")]
    jobs += [(f"twice {k}", lambda k=k: twice(k)) for k in ("slide", "shape")]
    jobs = [j for j in jobs if not ONLY or ONLY in j[0]]
    for name, job in jobs:
        try: job()
        except Invalid as e: INVALIDS.append(f"{tag} {name}"); shot(f"invalid-{name}"); print(f"INVALID: {tag} {name}: {e}", flush=True)


def main(origin, app):
    b = os.environ.get("SBK_BROWSER") or "chromium"; tag = f"{b} {origin} {app}"
    base = os.environ["SBK_BASE"] = SECURE if origin == "secure" else SECURE.replace("localhost", own_address())
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page; p.add_init_script(PAGE)
        reader = c.new_page(); reader.set_content("<textarea id=t style='width:90vw;height:80vh'></textarea>")
        js = lambda e: json.loads(p.evaluate(f"async () => await {HOOK[app]}.wait({HOOK[app]}.{e})"))
        state = lambda: js("state()").get("ok") or {}

        def said():
            m = state().get("bar" if app in ("docs", "slides", "cuts") else "message_bar"); return m.get("text") if isinstance(m, dict) else m

        def screen(x, y):
            return p.evaluate("""([x, y]) => window.mozInnerScreenX !== undefined ? [Math.round(mozInnerScreenX + x), Math.round(mozInnerScreenY + y)]
                : [Math.round(screenX + (outerWidth - innerWidth) / 2 + x), Math.round(screenY + outerHeight - innerHeight + y)]""", [x, y])

        def click(x, y): xdo("mousemove", *screen(x, y), "click", 1); time.sleep(0.6)

        def target(*names):
            end = time.time() + 6; t = {}
            while time.time() < end:
                t = state().get("targets") or {}
                for n in names:
                    if t.get(n): x, y, *wh = t[n]; return (x + wh[0] / 2, y + wh[1] / 2) if len(wh) == 2 else (x, y)
                time.sleep(0.2)
            raise Invalid(f"no target {names}: {sorted(t)[:80]}")

        def menu(entry):
            for n in ("Edit", entry): click(*target(f"menu:{n}", f"item:{n}", f"entry:{n}", n))

        def put_old():
            """Another program's text on the clipboard."""
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", "OLD"); keys("ctrl+a", "ctrl+c"); p.bring_to_front(); time.sleep(0.4)

        def clipboard():
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", ""); keys("ctrl+v"); got = reader.input_value("#t").strip(); p.bring_to_front(); time.sleep(0.4)
            return got

        kind, path = {"docs": ("doc", "/docs/"), "slides": ("slides", "/slides/"), "cuts": ("slides", "/slides/")}.get(app, ("sheet", "/")); name = s.unique("c430s")
        r = c.request.post(base + f"/api/new?kind={kind}&name={quote(name)}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: raise Invalid(f"new file: {r.status} {r.text()[:200]}")
        s.goto("/?test" if app == "drive" else f"{path}?file={r.json()['id']}&test", page=p); time.sleep(5)
        secure = p.evaluate("[isSecureContext, !!navigator.clipboard]")
        if secure != [origin == "secure"] * 2: raise Invalid(f"secure page and clipboard: {secure} on {origin}")
        put_old()
        if clipboard() != "OLD": raise Invalid("the reading page does not read the clipboard")

        if app == "cuts": return cuts(s, p, js, state, click, menu, clipboard, put_old, tag)

        def fill(text):
            """`text` selected in the app, ready to be copied."""
            if app == "sheets":
                r = js(f"run('selection.set',{json.dumps({'range': 'A1'})})"); r2 = js(f"run('cell.set',{json.dumps({'cell': 'A1', 'input': text})})")
                if "err" in r or "err" in r2: raise Invalid(f"{r} {r2}")
                click(700, 560); js(f"run('selection.set',{json.dumps({'range': 'A1'})})"); time.sleep(0.4)
            elif app == "docs": p.mouse.click(640, 400); time.sleep(0.4); keys("ctrl+a", "BackSpace"); keys(*text); keys("ctrl+a")
            elif app == "slides":
                # A text box of its own each time, opened with a double click; the one before goes.
                keys("Escape", "Escape"); keys("ctrl+a"); keys("Delete")
                r = js("run('insert.textBox',{\"rect\":[100,60,500,60]})")
                if "err" in r: raise Invalid(f"text box: {r}")
                time.sleep(0.5); xdo("mousemove", *screen(631, 280), "click", "--repeat", 2, "--delay", 120, 1); time.sleep(0.8)
                keys(*text); keys("ctrl+a")
                if text not in str(state().get("shapeDump")): p.screenshot(path=os.path.join(s.shots, f"{b}-{origin}-slides-typed.png")); raise Invalid("what was typed is not on the slide")

        def drive():
            if state().get("screen") != "home": raise Invalid("not in Drive")
            t = state().get("targets") or {}; at = next((k for k in t if name in k), None)
            if not at: raise Invalid(f"the file has no target: {sorted(t)[:60]}")
            click(*target(at))
        ways = [(way, what) for what in ("copy", "cut") for way in (("key",) if app == "drive" else ("key", "menu"))]
        letters = lambda: "q" + "".join(secrets.choice("bcdfghkmnpqrstvwz") for _ in range(7))
        go = lambda way, what: keys("ctrl+c" if what == "copy" else "ctrl+x") if way == "key" else menu(what.capitalize())
        for how in HOW:
            for way, what in ways:
                text = letters(); case = f"{tag}: {what} by {way}"
                try:
                    put_old()
                    if app == "drive": drive(); text = "Starbase: 1 item " + ("copied" if what == "copy" else "cut")
                    else: fill(text)
                    if how == "works":
                        go(way, what); time.sleep(0.5); m = said(); got = clipboard()
                        check(got == text, f"{case} reaches the clipboard", f"wanted {text!r}, got {got!r}")
                        check(m not in (COPY, CUT, CUT_TEXT), f"{case} says no failure", m)
                    else:
                        p.evaluate("window.__refuse = true; window.__refused = 0"); go(way, what); time.sleep(0.8); m = said(); refused = p.evaluate("window.__refused"); p.evaluate("window.__refuse = false")
                        p.screenshot(path=os.path.join(s.shots, f"{b}-{origin}-{app}-{what}-{way}.png"))
                        want = COPY if what == "copy" else CUT if app in ("sheets", "drive") else CUT_TEXT
                        check(m == want, f"{case} refused by the clipboard is said", f"{m!r}; refused {refused} times")
                        if not refused and m != want: print(f"NOTE {case}: the clipboard was never asked", flush=True)
                        got = clipboard()
                        if got != "OLD": raise Invalid(f"the clipboard was to refuse, it holds {got!r}")
                        if want == CUT_TEXT:
                            p.bring_to_front(); keys("ctrl+z"); keys("ctrl+a"); keys("ctrl+c"); got = clipboard()
                            check(text in got, f"{case}: Undo brings the text back", got)
                except Invalid as e: INVALIDS.append(case); print(f"INVALID: {case} {how}: {e}", flush=True)


SECURE = os.environ.get("SBK_BASE", "http://localhost:3099")
for origin in ORIGINS:
    for app in APPS:
        try: main(origin, app)
        except Exception as e: INVALIDS.append(f"{origin} {app}"); print(f"INVALID: {origin} {app}: {type(e).__name__} {str(e)[:600]}", flush=True)
print(f"DONE checks {N} fails: {FAILS} invalid: {INVALIDS}", flush=True)
sys.exit(1 if FAILS else 3 if INVALIDS or not N else 0)
