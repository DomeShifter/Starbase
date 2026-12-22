#!/usr/bin/env python3
# Last updated: 2026-12-22T11:37:39Z
"""Card 403: a crashed page says so and offers Reload, in Sheets, Docs and Slides; a page that only looks dead does not.
Real input, Chromium and Firefox. In each app, on a freshly opened file:
  quiet   no message, and the app still answers, after each of: 6 s of blocked page (slow page), all of the browser's
          processes stopped for 10 s (a sleeping computer), 5 s as a hidden tab, an error thrown by another script; and in
          Chromium also 5 s frozen by the browser itself.
  leave   with unsaved changes and no crash, reloading does ask "Leave site?" (the control for the next step).
  panic   the test hook crashes the app inside a frame: the message appears once, with the agreed words, over the whole
          page; it stays one; a real click on Reload brings the working app back, with no "Leave site?" question.
  trap    the same for a stop with no panic (what running out of memory does), in the light look.
  entered the same with a change that was entered (Enter pressed) while offline, so it never reached the server.
The quiet checks and the crash checks use the same read, in the same page: the crash is their positive control.
Run: starbase-browser-kit run JOB testing/card403-crash-message-input.py [chromium|firefox]"""
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
WORDS = "Starbase stopped working. Changes that were not saved yet may be lost."
APPS = {"sheets": "starsheets", "docs": "stardocs", "slides": "starslides"}
READ = """() => { const all = document.querySelectorAll('#sb-crash'), c = all[0]; if (!c) return {n: all.length};
  const r = c.getBoundingClientRect(), b = c.querySelectorAll('button'), q = b[0].getBoundingClientRect(), p = c.querySelector('p');
  const x = q.x + q.width / 2, y = q.y + q.height / 2;
  return {n: all.length, words: p.innerText, buttons: [...b].map(e => e.innerText), x, y, ground: getComputedStyle(c).backgroundColor,
    top: document.elementFromPoint(x, y) === b[0] && [[2, 2], [innerWidth - 3, innerHeight - 3]].every(a => document.elementFromPoint(...a) === c),
    whole: r.x === 0 && r.y === 0 && r.width === innerWidth && r.height === innerHeight,
    middle: Math.abs(x - innerWidth / 2) < 2 && Math.abs((p.getBoundingClientRect().top + q.bottom) / 2 - innerHeight / 2) < 2}; }"""

# Whether the message's font has arrived (the message names it first).
FONT = """() => [...document.fonts].some(f => f.family.replace(/['"]/g, '') === 'SS Roboto' && f.status === 'loaded')"""

# Whether the page's own guard would make the browser ask "Leave site?" now.
ASKS = """() => { const e = document.createEvent('BeforeUnloadEvent'); e.initEvent('beforeunload', false, true);
  dispatchEvent(e); return e.defaultPrevented; }"""


def below(pid):
    """Every process this script started, directly or not."""
    out = subprocess.run(["ps", "-eo", "pid=,ppid="], capture_output=True, text=True).stdout
    kids = {}
    for line in out.splitlines():
        p, parent = map(int, line.split())
        kids.setdefault(parent, []).append(p)
    found, todo = [], [pid]
    while todo:
        for k in kids.get(todo.pop(), []):
            found.append(k)
            todo.append(k)
    return [p for p in found if state_of(p) not in ("gone", "Z")]  # not the ps that listed them


def signal_all(pids, sig):
    for p in pids:
        try:
            os.kill(p, sig)
        except ProcessLookupError:
            pass  # it ended by itself


def state_of(pid):
    try:
        return Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()[0]
    except OSError:
        return "gone"


def run(browser, base, app, name):
    """One app in a browser of its own (Firefox keeps the memory of every page it loaded: all three passed 2 GB)."""
    wrong = []

    def ok(name, cond, detail=""):
        if not cond:
            wrong.append(f"[{browser}] {name}: {detail}")
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name} {'' if cond else detail}", flush=True)

    with Session(browser, base=base, outdir=os.environ.get("SBK_SHOTS", "shots"), theme="dark") as s:
        asked = []
        with s.setup():
            s.sign_in("ada")
            s.pg.on("dialog", lambda d: (asked.append(d.type), d.accept()))

        def page():
            return s.pg.evaluate(READ)

        def quiet(app, what):
            time.sleep(3)  # several looks of the page's one-second timer
            seen = page()
            ok(f"{app}: no message after {what}", seen == {"n": 0}, seen)
            state = s.snapshot()
            ok(f"{app}: the app still answers after {what}", isinstance(state, dict) and len(state) > 0, state)

        cut = [False]  # whether the network is cut

        def network(on):
            cut[0] = not on
            s.ctx.set_offline(not on)

        def socket(ws):
            """Sheets sends its changes over a WebSocket, which set_offline leaves open: while cut, nothing goes out."""
            server = ws.connect_to_server()
            ws.on_message(lambda m: None if cut[0] else server.send(m))

        def enter_offline(app):
            network(False)
            type_in(app)
            s.pg.keyboard.press("Enter")
            time.sleep(4)  # longer than any save waits before it starts
            s.need(s.pg.evaluate(ASKS) is True, "the entered change is still unsaved")
            if app == "sheets":
                s.need(s.pg.evaluate("window.__ssUnsaved") is True, "Sheets' own page guard is on")

        def type_in(app):
            s.click_xy(640, 430)
            s.pg.keyboard.type("not saved yet", delay=20)
            if app == "slides":
                s.hook("slide.new")  # a click there may not land in a text box

        def once_unsaved(act):
            """Does `act` in the very moment there are unsaved changes: asked from here, a save could get in between."""
            s.pg.evaluate("([asks, act]) => { asks = eval(asks); act = eval(act); window.__did = 0; const t = setInterval(() => {"
                          " if (asks()) { clearInterval(t); window.__did = 1; act(); } }, 10); }", [ASKS, act])

        def leaving(app, name):
            """The control for "Reload asks nothing": with no crash, the browser does ask."""
            asked.clear()
            s.pg.evaluate("window.__before = 1")
            type_in(app)
            once_unsaved("() => location.reload()")
            back = s.wait_for(lambda: s.pg.evaluate(f"!window.__before && !!window.{name}"), secs=90)
            ok(f"{app}: a page that did not crash still asks 'Leave site?'", back and asked == ["beforeunload"], asked)
            quiet(app, "leaving with unsaved changes")

        def crash(app, name, how, ground, entered=False):
            ok(f"{app} {how}: no message before the crash", page() == {"n": 0}, page())
            (enter_offline if entered else type_in)(app)
            once_unsaved(f"() => window.{name}.crash('{how}')")
            s.need(s.wait_for(lambda: s.pg.evaluate("window.__did") == 1, secs=5, every=0.1), "there were unsaved changes to crash with")
            how += " entered offline" if entered else ""
            asked.clear()
            s.wait_for(lambda: page()["n"], secs=15)
            seen = page()
            if not seen["n"]:
                return ok(f"{app} {how}: the message appears", False, seen)
            ok(f"{app} {how}: the agreed words", seen["words"] == WORDS, seen)
            ok(f"{app} {how}: one button, Reload", seen["buttons"] == ["Reload"], seen)
            ok(f"{app} {how}: over the whole page, in the middle", seen["whole"] and seen["top"] and seen["middle"], seen)
            ok(f"{app} {how}: ground {ground}", seen["ground"] == ground, seen)
            s.need(s.pg.evaluate(ASKS) is True, "there are unsaved changes: leaving any other way would ask")
            if entered:
                network(True)  # so that Reload can load; the stopped app sends nothing any more
            else:
                ok(f"{app} {how}: in Starbase's own font", s.wait_for(lambda: s.pg.evaluate(FONT), secs=10), s.pg.evaluate(FONT))
            address = s.pg.url
            s.shot(f"card403-{app}-{how.replace(' ', '-')}-{browser}")
            time.sleep(4)
            ok(f"{app} {how}: still one message", page()["n"] == 1, page())
            s.pg.evaluate("window.__before = 1")
            s.pg.mouse.move(seen["x"], seen["y"], steps=4)
            s.pg.mouse.click(seen["x"], seen["y"])
            back = s.wait_for(lambda: s.pg.evaluate(f"!window.__before && !!window.{name}"), secs=90)
            ok(f"{app} {how}: Reload loads the page again", back, s.pg.url)
            ok(f"{app} {how}: Reload asks no 'Leave site?'", asked == [], asked)
            ok(f"{app} {how}: Reload opens the same file", back and s.pg.url == address, (address, s.pg.url))
            state = s.snapshot() if back else None
            ok(f"{app} {how}: the app works again", isinstance(state, dict) and page() == {"n": 0}, state)

        with s.setup():
            s.open(app)
            s.need(isinstance(s.snapshot(), dict), f"{app} is open")
            s.need(s.pg.evaluate(f"typeof window.{name}.crash") == "function", "the test hook can crash the app")
        quiet(app, "opening")

        took = s.pg.evaluate("() => { const t = performance.now(); while (performance.now() - t < 6000); return performance.now() - t; }")
        s.need(took >= 6000, "the page was blocked", took)
        quiet(app, "6 s of blocked page")

        pids = below(os.getpid())
        t = time.time()
        try:
            signal_all(pids, signal.SIGSTOP)
            time.sleep(10)
            stopped = [state_of(p) for p in pids]
        finally:
            signal_all(pids[::-1], signal.SIGCONT)
        awake = [x for x in stopped if x not in ("T", "gone")]
        s.need(stopped.count("T") > 2 and not awake and time.time() - t >= 10, "the browser was asleep", stopped)
        quiet(app, "10 s asleep")

        hide = "(on) => { for (const [k, v] of [['hidden', on], ['visibilityState', on ? 'hidden' : 'visible']])" \
               " Object.defineProperty(document, k, {configurable: true, get: () => v});" \
               " document.dispatchEvent(new Event('visibilitychange')); return document.hidden; }"
        s.need(s.pg.evaluate(hide, True) is True, "the page is hidden")
        time.sleep(5)
        ok(f"{app}: no message while hidden", page() == {"n": 0}, page())
        s.need(s.pg.evaluate(hide, False) is False, "the page is shown again")
        quiet(app, "5 s hidden")

        if browser == "chromium":
            cdp = s.ctx.new_cdp_session(s.pg)
            cdp.send("Page.setWebLifecycleState", {"state": "frozen"})
            time.sleep(5)
            cdp.send("Page.setWebLifecycleState", {"state": "active"})
            quiet(app, "5 s frozen by the browser")

        s.pg.evaluate("() => { window.__errors = 0; addEventListener('error', () => window.__errors++);"
                      " setTimeout(() => { throw new Error('card403: another script'); }, 0); }")
        time.sleep(1)
        s.need(s.pg.evaluate("window.__errors") == 1, "the page reported the error")
        quiet(app, "an error in another script")

        leaving(app, name)
        crash(app, name, "panic", "rgb(14, 18, 38)")
        s.pg.evaluate("localStorage.setItem('starbase.scheme', 'light')")
        s.pg.route_web_socket("**/*", socket)  # from the next load on: the trap's Reload
        crash(app, name, "trap", "rgb(255, 255, 255)")
        crash(app, name, "panic", "rgb(14, 18, 38)", entered=True)  # every load starts dark (Session's theme)
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    which = pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium")
    wrong = [w for app, name in APPS.items() for w in run(which, os.environ.get("SBK_BASE"), app, name)]
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
