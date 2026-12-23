#!/usr/bin/env python3
"""Card 430: in Slides each of Ctrl+X, Ctrl+C, Ctrl+V, Shift+Delete and the menu's Cut and Copy happens once: on a slide in
the list, a shape, a picture, table cells and text. Exactly that goes; it is on the clipboard; Ctrl+V brings back one; one
Undo is enough. Real keyboard and mouse (xdotool): the browser sends the key press and its own cut, copy or paste.
Args: secure, http (both)   only=<part of a case's name>
Secure = http://localhost, which browsers treat like https. http = this machine's own address, where the page has no
clipboard of its own (checked): Slides' copy stays in Slides there, so what is on the clipboard is not looked at.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-slides-once-input.py [args]
Exit 1 on a FAIL, 3 when a case itself was broken."""
import json, os, secrets, socket, subprocess, sys, time
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
A = sys.argv[1:]
ORIGINS = [a for a in ("secure", "http") if a in A] or ["secure", "http"]
ONLY = next((a[5:] for a in A if a.startswith("only=")), "")
THUMB1, THUMB2 = (130, 185), (130, 315)  # slides 1 and 2 in the list
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M/wHwAEBgIApD5fRAAAAABJRU5ErkJggg=="
NAMES = ["ONE", "TWO", "THREE"]
FAILS, INVALIDS, N = [], [], 0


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


def cases(s, p, state, run, click, menu, clipboard, put_old, tag, secure):
    """A new deck of three slides each time; the slide is clicked in the list with the mouse."""
    def slides():
        """The titles in the deck, in order."""
        got = []
        for i in range(state()["slides"]):
            run("slide.go", index=i); dump = state()["shapeDump"]; got.append(next((n for n in NAMES if n in dump), "?"))
        return got

    def deck():
        old = state()["slides"]
        for k, n in enumerate(NAMES): run("slide.new", at=old + k); run("slide.go", index=old + k); run("insert.textBox", rect=[100, 300, 300, 40], text=n)
        run("slide.selectSlides", indices=list(range(old))); run("slide.delete"); got = slides()
        if got != NAMES: raise Invalid(f"the deck is {got}")
        run("slide.go", index=0); time.sleep(0.5); click(*THUMB1)

    def add(kind):
        if kind == "shape": run("shape.insert", preset="star5", rect=[300, 60, 100, 60])
        else: run("insert.picture", name="p.png", data=PNG, rect=[300, 60, 100, 60])
        time.sleep(0.6)

    def has(): t = state(); return (t["slides"], t["shapeCount"])

    def on_clipboard(what, want):
        if secure: got = clipboard(); check(got in want, f"{tag}: {what}: on the clipboard", repr(got))

    shot = lambda n: p.screenshot(path=os.path.join(s.shots, f"{tag}-{n}.png".replace(" ", "-").replace(":", "")))
    press = {"Ctrl+X": lambda: keys("ctrl+x"), "Shift+Delete": lambda: keys("shift+Delete"), "menu Cut": lambda: menu("Cut")}
    # What stands for a thing without text; nothing at all after the menu's Cut.
    MARK = ("\u2060", "")

    def slide(way):
        deck(); click(*THUMB2)
        if state()["current"] != 1: shot("thumb"); raise Invalid(f"slide 2 was not clicked: {state()['current']}")
        put_old(); shot(f"slide-{way}-before"); press[way](); time.sleep(0.8); shot(f"slide-{way}-after"); got = slides()
        check(got == ["ONE", "THREE"], f"{tag}: {way} on slide 2 of 3 takes only that slide", got); on_clipboard(f"{way} on a slide", MARK)
        run("slide.go", index=0); click(*THUMB1); keys("ctrl+v"); time.sleep(0.8); got = slides()
        check(got == NAMES, f"{tag}: Ctrl+V after {way} brings the slide back, once", got)
        deck(); click(*THUMB2); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); got = slides()
        check(got == NAMES, f"{tag}: one Undo after {way} on a slide", got)

    def thing(kind, way):
        """A shape or a picture on slide 1."""
        deck(); add(kind); n = has()[1]; put_old(); press[way](); time.sleep(0.8); shot(f"{kind}-{way}-after"); now = has()
        check(now == (3, n - 1), f"{tag}: {way} on a {kind} takes only the {kind}", f"slides, things {now}, before (3, {n})"); on_clipboard(f"{way} on a {kind}", MARK)
        keys("ctrl+v"); time.sleep(0.8); now = has(); check(now == (3, n), f"{tag}: Ctrl+V after {way} brings the {kind} back, once", now)
        deck(); add(kind); press[way](); time.sleep(0.5); keys("ctrl+z"); time.sleep(0.5); now = has(); check(now == (3, n), f"{tag}: one Undo after {way} on a {kind}", now)

    def cells(way):
        deck(); i = (run("insert.table", rows=2, cols=2, rect=[100, 60, 500, 90]) or {}).get("id")
        for k, w in enumerate(["aa", "bb", "cc", "dd"]): run("text.edit", **({"id": i} if i else {}), cell=[k // 2, k % 2]); run("text.insert", text=w)
        run("text.exit"); run("table.selectCells", **{"from": [0, 0], "to": [0, 1]}); time.sleep(0.4)
        put_old(); press[way](); time.sleep(0.8); shot(f"cells-{way}-after"); now = state(); dump = now["shapeDump"]
        check(now["slides"] == 3 and '"aa"' not in dump and '"dd"' in dump, f"{tag}: {way} on table cells empties only them", f"slides {now['slides']}")
        on_clipboard(f"{way} on table cells", ("aa\tbb",)); keys("ctrl+z"); time.sleep(0.5); dump = state()["shapeDump"]
        check('"aa"' in dump and '"bb"' in dump, f"{tag}: one Undo after {way} on table cells")

    def text(way):
        """Text in a text box: cut and pasted back in the same place."""
        deck(); i = run("insert.textBox", rect=[100, 60, 500, 60], text="word")["id"]; run("text.edit", id=i); run("text.selectAll"); time.sleep(0.4)
        get = lambda: run("text.get", id=i)["text"].strip()
        put_old(); press[way](); time.sleep(0.6); check(get() == "", f"{tag}: {way} takes the text", get()); on_clipboard(f"{way} on text", ("word",))
        keys("ctrl+v"); time.sleep(0.6); check(get() == "word", f"{tag}: Ctrl+V after {way} brings the text back, once", get())
        keys("ctrl+z"); keys("ctrl+z"); check(get() == "word", f"{tag}: one Undo for the paste and one for {way} on text", get())

    def twice(kind):
        deck()
        if kind != "slide": add(kind)
        k = 0 if kind == "slide" else 1; before = has()[k]; put_old(); keys("ctrl+c"); keys("ctrl+v"); time.sleep(0.8); now = has()[k]
        check(now == before + 1, f"{tag}: Ctrl+C, Ctrl+V of a {kind} gives one more", f"{before} -> {now}")
        check("OLD" not in state()["shapeDump"], f"{tag}: Ctrl+C, Ctrl+V of a {kind} brings no older text")
        keys("ctrl+z"); time.sleep(0.5); now = has()[k]; check(now == before, f"{tag}: one Undo after Ctrl+V of a {kind}", now)

    def copy_menu(kind):
        deck(); add(kind); n = has()[1]; put_old(); menu("Copy"); time.sleep(0.5); keys("ctrl+v"); time.sleep(0.8); now = has()
        check(now == (3, n + 1), f"{tag}: menu Copy, Ctrl+V of a {kind} gives one more", f"{n} -> {now[1]}")

    def paste_menu():
        deck(); add("shape"); n = has()[1]; keys("ctrl+c"); menu("Paste"); time.sleep(0.8); now = has()
        check(now == (3, n + 1), f"{tag}: Ctrl+C, menu Paste of a shape gives one more", f"{n} -> {now[1]}")

    def elsewhere():
        """Text copied in another page goes in once, without Slides' own last copy."""
        deck(); add("shape"); keys("ctrl+c"); put_old(); click(*THUMB1); n = has(); keys("ctrl+v"); time.sleep(0.8); now = has(); times = state()["shapeDump"].count('"OLD"')
        check(now == (n[0], n[1] + 1) and times == 1, f"{tag}: text from another page is pasted once and alone", f"{n} -> {now}, OLD {times} times")

    jobs = [(f"slide {w}", lambda w=w: slide(w)) for w in press] + [(f"{k} {w}", lambda k=k, w=w: thing(k, w)) for k in ("shape", "picture") for w in press]
    jobs += [(f"{k} {w}", lambda f=f, w=w: f(w)) for k, f in (("cells", cells), ("text", text)) for w in press]
    jobs += [(f"twice {k}", lambda k=k: twice(k)) for k in ("slide", "shape", "picture")] + [(f"menu copy {k}", lambda k=k: copy_menu(k)) for k in ("shape", "picture")]
    jobs += [("menu paste", paste_menu), ("elsewhere", elsewhere)]
    for name, job in jobs:
        if ONLY not in name: continue
        try: job()
        except Invalid as e: INVALIDS.append(f"{tag} {name}"); shot(f"invalid-{name}"); print(f"INVALID: {tag} {name}: {e}", flush=True)


def main(origin):
    b = os.environ.get("SBK_BROWSER") or "chromium"
    base = os.environ["SBK_BASE"] = SECURE if origin == "secure" else SECURE.replace("localhost", own_address())
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page
        reader = c.new_page(); reader.set_content("<textarea id=t style='width:90vw;height:80vh'></textarea>"); p.bring_to_front()
        js = lambda e: json.loads(p.evaluate(f"async () => await starslides.wait(starslides.{e})"))
        state = lambda: js("state()").get("ok") or {}

        def run(cmd, **a):
            r = js(f"run({json.dumps(cmd)},{json.dumps(a)})")
            if "err" in r: raise Invalid(f"{cmd}: {r}")
            return r.get("ok")

        def click(x, y):
            at = p.evaluate("""([x, y]) => window.mozInnerScreenX !== undefined ? [Math.round(mozInnerScreenX + x), Math.round(mozInnerScreenY + y)]
                : [Math.round(screenX + (outerWidth - innerWidth) / 2 + x), Math.round(screenY + outerHeight - innerHeight + y)]""", [x, y])
            xdo("mousemove", *at, "click", 1); time.sleep(0.6)

        def menu(entry):
            for n in ("Edit", entry):
                end = time.time() + 6; t = {}
                while not (q := t.get(f"menu:{n}") or t.get(f"item:{n}")):
                    if time.time() > end: raise Invalid(f"no {n} in the menu: {sorted(t)[:60]}")
                    time.sleep(0.2); t = state().get("targets") or {}
                click(q[0] + q[2] / 2, q[1] + q[3] / 2) if len(q) == 4 else click(*q)

        def put_old():
            """Another page's text on the clipboard."""
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", "OLD"); keys("ctrl+a", "ctrl+c"); p.bring_to_front(); time.sleep(0.4)

        def clipboard():
            reader.bring_to_front(); reader.click("#t"); reader.fill("#t", ""); keys("ctrl+v"); got = reader.input_value("#t"); p.bring_to_front(); time.sleep(0.4)
            return got.strip(" \r\n")

        r = c.request.post(base + f"/api/new?kind=slides&name={quote(s.unique('c430d'))}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: raise Invalid(f"new file: {r.status} {r.text()[:200]}")
        s.goto(f"/slides/?file={r.json()['id']}&test", page=p); time.sleep(5)
        secure = p.evaluate("[isSecureContext, !!navigator.clipboard]")
        if secure != [origin == "secure"] * 2: raise Invalid(f"secure page and clipboard: {secure} on {origin}")
        put_old()
        if clipboard() != "OLD": raise Invalid("the reading page does not read the clipboard")
        cases(s, p, state, run, click, menu, clipboard, put_old, f"{b} {origin}", origin == "secure")


SECURE = os.environ.get("SBK_BASE", "http://localhost:3099")
for origin in ORIGINS:
    try: main(origin)
    except Exception as e: INVALIDS.append(origin); print(f"INVALID: {origin}: {type(e).__name__} {str(e)[:600]}", flush=True)
print(f"DONE checks {N} fails: {FAILS} invalid: {INVALIDS}", flush=True)
sys.exit(1 if FAILS else 3 if INVALIDS or not N else 0)
