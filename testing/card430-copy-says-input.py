#!/usr/bin/env python3
"""Card 430: what Sheets, Docs and Slides copy or cut is really on the computer's clipboard, by key and from the Edit menu,
on a secure page and on a plain http one; and when the clipboard refuses, a message says so and Undo brings cut text back.
Real keyboard and mouse (xdotool). The clipboard is read by pasting into a page that is not Starbase's; another text was
put there first, so a copy that did nothing shows as OLD.
Args: secure, http (both)   sheets, docs, slides, notes, drive, photos, links, album, box (all)   works, refused, again (all)
again = the clipboard refuses once and takes the next copy: the message goes. drive says nothing when the clipboard refuses, as
Ctrl+V in Drive works all the same; photos (a picture in a Photos folder) does say so.
links = Share's Copy link and Copy public link in Sheets, Docs and Slides. album = Copy link of a Photos album, and the page
still answers. box = in Slides, a shape copied and then text in a text box: the menu's Paste brings the text.
What Slides cuts and pastes is in card430-slides-once-input.py.
Secure = http://localhost, which browsers treat like https. http = this machine's own address, where the browser gives the
page no clipboard of its own (checked).
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card430-copy-says-input.py [args]
A case that could not run is written down (NOT RUN) and the rest goes on; the last line names every FAIL and every case not run.
Exit 1 on a FAIL, 3 when only cases that could not run are left."""
import json, os, secrets, socket, struct, subprocess, sys, time, zlib
from urllib.parse import quote
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
A = sys.argv[1:]
pick = lambda *all_: [a for a in all_ if a in A] or list(all_)
ORIGINS, APPS, HOW = pick("secure", "http"), pick("sheets", "docs", "slides", "notes", "drive", "photos", "links", "album", "box"), pick("works", "refused", "again")
HOOK = {"sheets": "starsheets", "docs": "stardocs", "slides": "starslides", "box": "starslides", "notes": "starsheets", "drive": "starsheets", "photos": "starsheets", "album": "starsheets"}
COPY, CUT, CUT_TEXT = "Couldn't copy, press Ctrl+C again", "Couldn't cut, press Ctrl+X again", "Couldn't cut. Undo brings it back"
LINK_NO, PUBLIC_NO = "Couldn't copy here: select the link above and press Ctrl+C.", "Couldn't copy here: select the address above and press Ctrl+C."
part = lambda kind, d: struct.pack(">I", len(d)) + kind + d + struct.pack(">I", zlib.crc32(kind + d))
# A new colour each time: a picture with the same bytes as one that is there already may be put with it.
png = lambda: b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", 320, 240, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress((b"\0" + secrets.token_bytes(3) * 320) * 240)) + part(b"IEND", b"")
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


def main(origin, app, link=False):
    b = os.environ.get("SBK_BROWSER") or "chromium"; tag = f"{b} {origin} {'link ' if link else ''}{app}"
    base = os.environ["SBK_BASE"] = SECURE if origin == "secure" else SECURE.replace("localhost", own_address())
    with session(browser=b, verify_theme=False) as s:
        c, p = s.ctx, s.page; p.add_init_script(PAGE)
        reader = c.new_page(); reader.set_content("<textarea id=t style='width:90vw;height:80vh'></textarea>")
        js = lambda e: json.loads(p.evaluate(f"async () => await {HOOK[app]}.wait({HOOK[app]}.{e})"))
        state = lambda: js("state()").get("ok") or {}

        def said():
            m = state().get("bar" if app in ("docs", "slides", "box") else "message_bar"); return m.get("text") if isinstance(m, dict) else m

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

        kind, path = {"docs": ("doc", "/docs/"), "slides": ("slides", "/slides/"), "box": ("slides", "/slides/")}.get(app, ("sheet", "/")); name = s.unique("c430s")
        r = c.request.post(base + f"/api/new?kind={kind}&name={quote(name)}&folder=&token=r{secrets.token_hex(5)}")
        if not r.ok: raise Invalid(f"new file: {r.status} {r.text()[:200]}")
        fid = r.json()["id"]
        if link:
            q = c.request.post(base + f"/api/files/{fid}/sharing", data={"public": {"on": True}}); public = (q.json().get("public") or {}).get("token") or ""
            if not public: raise Invalid(f"no public link: {q.status} {q.text()[:200]}")
        if app == "album":
            q = c.request.post(base + "/api/photos/albums", data={"name": name, "files": []})
            if not q.ok: raise Invalid(f"new album: {q.status} {q.text()[:200]}")
            me = next(x["username"] for x in c.request.get(base + f"/api/files/{fid}/sharing").json()["people"] if x["role"] == "owner"); album = f"/?app=photos&album={quote(me + '/' + str(q.json()['id']), safe='')}&test"
        if app == "photos":
            q = c.request.post(base + f"/api/files?name={quote(name)}.png&folder=&as_is=1", data=png(), headers={"Content-Type": "application/octet-stream"})
            if not q.ok: raise Invalid(f"no picture: {q.status} {q.text()[:200]}")
            pic, t0 = q.json().get("id"), time.time()
            while True:
                # Opening the folder makes the server look there now. This account was made a moment ago, and a file
                # put in a folder before the server watches it is otherwise found by the hourly round only.
                c.request.get(base + "/api/photos?folder=" + quote(q.json().get("folder") or ""))
                a = c.request.get(base + "/api/photos?all=1"); have = (a.json().get("photos") or []) if a.ok else []
                if any(x.get("name") == name + ".png" or x.get("id") == pic for x in have): break
                if time.time() - t0 > 240: raise Invalid(f"Photos does not list the picture {name}.png ({pic}) after 240 s: {a.status}, {len(have)} pictures, waiting {a.json().get('waiting') if a.ok else a.text()[:200]}, the last {[x.get('name') for x in have[-3:]]}; uploaded: {q.text()[:200]}")
                time.sleep(2)
            print(f"NOTE {tag}: Photos listed the picture after {time.time() - t0:.0f} s", flush=True)
        s.goto("/?app=photos&test" if app == "photos" else album if app == "album" else "/?test" if app in ("drive", "notes", "album") else f"{path}?file={fid}&test", page=p); time.sleep(5)
        secure = p.evaluate("[isSecureContext, !!navigator.clipboard]")
        if secure != [origin == "secure"] * 2: raise Invalid(f"secure page and clipboard: {secure} on {origin}")
        put_old()
        if clipboard() != "OLD": raise Invalid("the reading page does not read the clipboard")

        shot = lambda n: p.screenshot(path=os.path.join(s.shots, f"{tag}-{n}.png".replace(" ", "-")))

        def button(names, want, what, no):
            """Presses a copy button; `want` is part of what must be on the clipboard."""
            for how in [h for h in HOW if h != "again"]:
                put_old(); at, was = target(*names), None
                while at != was: time.sleep(0.7); at, was = target(*names), at  # the window grows once the public link is there
                p.evaluate(f"window.__refuse = {json.dumps(how == 'refused')}; window.__refused = 0"); click(*at); time.sleep(0.2); says = [w for w in ("Copied", LINK_NO, PUBLIC_NO) if w in (state().get("targets") or {})]
                refused = p.evaluate("window.__refused"); p.evaluate("window.__refuse = false"); shot(f"{what}-{how}"); got = clipboard()
                if how == "works": check(want in got, f"{tag}: {what} reaches the clipboard", f"wanted {want!r}, got {got!r}")
                elif got != "OLD" or not refused: raise Invalid(f"{what}: the clipboard was to refuse: asked {refused} times, holds {got!r}")
                want_says = "Copied" if how == "works" else no
                check(want_says in says and (how == "works" or "Copied" not in says), f"{tag}: {what} {how}: the window says {want_says!r}", says); time.sleep(2)

        if link:
            click(*target("Share", "bar:share")); time.sleep(1.5); button(["share: copy link"], fid, "Copy link", LINK_NO); button(["Copy public link"], public, "Copy public link", PUBLIC_NO)
            return
        if app == "album":
            click(*target("pill-Share")); time.sleep(1.5); button(["Copy link (needs sign-in)", "Copied"], "album=", "Copy link", LINK_NO)
            time.sleep(2)
            try: click(*target("Copy link (needs sign-in)")); alive = bool(state().get("targets"))
            except Invalid: alive = False
            check(alive, f"{tag}: the page still answers after Copy link"); return
        if app == "box":
            run = lambda cmd, **a: js(f"run({json.dumps(cmd)},{json.dumps(a)})")
            run("shape.insert", preset="star5", rect=[300, 60, 100, 60]); time.sleep(0.6); n = state()["shapeDump"].count('"star5"')
            if n != 1: raise Invalid(f"{n} shapes on the slide")
            put_old(); keys("ctrl+c"); click(*target("Share", "bar:share")); time.sleep(1.5); click(*target("share: search")); keys(*"boxtext"); keys("ctrl+a", "ctrl+c"); shot("box"); keys("Escape", "Escape"); time.sleep(0.5)
            menu("Paste"); time.sleep(1.5); shot("pasted"); dump = state()["shapeDump"]; stars = dump.count('"star5"')
            check("boxtext" in dump and stars == 1, f"{tag}: the menu's Paste brings the text of the box, not the older shape", f"text {dump.count('boxtext')}, shapes {stars}"); return

        def fill(text):
            """`text` selected in the app, ready to be copied."""
            if app == "sheets":
                r = js(f"run('selection.set',{json.dumps({'range': 'A1'})})"); r2 = js(f"run('cell.set',{json.dumps({'cell': 'A1', 'input': text})})")
                if "err" in r or "err" in r2: raise Invalid(f"{r} {r2}")
                click(700, 560); js(f"run('selection.set',{json.dumps({'range': 'A1'})})"); time.sleep(0.4)
            elif app == "notes":
                if "notes:new-text" not in (state().get("targets") or {}): click(*target("bar:logo")); click(*target("bar:app:notes")); time.sleep(2)
                click(*target("notes:new-text")); keys("ctrl+a", "BackSpace"); keys(*text); keys("ctrl+a"); time.sleep(1.5)  # a plain text box: Undo knows only what stood there for a second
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
        def picture():
            """A picture chosen with Ctrl and a click."""
            end, at, items = time.time() + 30, None, []
            while at is None and time.time() < end:
                items = ((state().get("home") or {}).get("photos") or {}).get("items") or []; at = next((i for i, x in enumerate(items) if x.get("id") == pic or x.get("name") == name + ".png"), None)
                if at is None: time.sleep(0.5)
            if at is None: raise Invalid(f"the page does not show the picture {name}.png: {[x.get('name') for x in items[:8]]}")
            x, y = target(f"photos:tile:{at}"); keys("Escape"); xdo("keydown", "ctrl"); click(x, y); xdo("keyup", "ctrl"); time.sleep(0.4)
        ways = [(way, what) for what in (("copy",) if app == "photos" else ("copy", "cut")) for way in (("key",) if app in ("drive", "notes", "photos") else ("key", "menu"))]
        letters = lambda: "q" + "".join(secrets.choice("bcdfghkmnpqrstvwz") for _ in range(7))
        go = lambda way, what: keys("ctrl+c" if what == "copy" else "ctrl+x") if way == "key" else menu(what.capitalize())
        for how in HOW:
            for way, what in ways:
                if how == "again" and (what == "cut" or app == "drive"): continue
                text = letters(); case = f"{tag}: {what} by {way}"
                try:
                    put_old()
                    if app == "drive": drive(); text = "Starbase: 1 item " + ("copied" if what == "copy" else "cut")
                    elif app == "photos": picture(); text = "Starbase: 1 item copied"
                    else: fill(text)
                    if how == "works":
                        go(way, what); time.sleep(0.5); m = said(); got = clipboard()
                        check(got == text, f"{case} reaches the clipboard", f"wanted {text!r}, got {got!r}")
                        check(m not in (COPY, CUT, CUT_TEXT), f"{case} says no failure", m)
                    elif how == "again":
                        p.evaluate("window.__refuse = true"); go(way, what); time.sleep(0.6); before = said(); p.evaluate("window.__refuse = false")
                        if before != COPY: raise Invalid(f"the refused copy said {before!r}")
                        go(way, what); time.sleep(0.6); m = said(); got = clipboard()
                        check(m != COPY and got == text, f"{case}: refused once, then copied: the message is gone", f"{m!r}, clipboard {got!r}")
                    else:
                        p.evaluate("window.__refuse = true; window.__refused = 0"); go(way, what); time.sleep(0.8); m = said(); refused = p.evaluate("window.__refused"); p.evaluate("window.__refuse = false")
                        p.screenshot(path=os.path.join(s.shots, f"{b}-{origin}-{app}-{what}-{way}.png"))
                        want = None if app == "drive" else COPY if what == "copy" else CUT if app == "sheets" else CUT_TEXT
                        if app == "drive": check(m not in (COPY, CUT, CUT_TEXT) and refused, f"{case} refused by the clipboard: nothing is said, Ctrl+V in Drive works", f"{m!r}; refused {refused} times")
                        else: check(m == want, f"{case} refused by the clipboard is said", f"{m!r}; refused {refused} times")
                        if not refused and m != want: print(f"NOTE {case}: the clipboard was never asked", flush=True)
                        got = clipboard()
                        if got != "OLD": raise Invalid(f"the clipboard was to refuse, it holds {got!r}")
                        if want == CUT_TEXT:
                            p.bring_to_front(); keys("ctrl+z"); keys("ctrl+a"); keys("ctrl+c"); got = clipboard()
                            check(text in got, f"{case}: Undo brings the text back", f"wanted {text!r}, got {got!r}")
                except Exception as e: INVALIDS.append(f"{case} {how}"); print(f"NOT RUN {case} {how}: {type(e).__name__} {str(e)[:600]}", flush=True)


SECURE = os.environ.get("SBK_BASE", "http://localhost:3099")
for origin in ORIGINS:
    for app in APPS:
        for a in ("sheets", "docs", "slides") if app == "links" else (app,):
            try: main(origin, a, app == "links")
            except Exception as e: INVALIDS.append(f"{origin} {app} {a}"); print(f"NOT RUN {origin} {app} {a}: {type(e).__name__} {str(e)[:600]}", flush=True)
# The kit calls a whole run invalid as soon as a line starts with "INVALID:", so that word comes only when nothing failed.
last = f"{N} checks, {len(FAILS)} failed: {FAILS}, {len(INVALIDS)} not run: {INVALIDS}"
if FAILS: print(f"ALL: {last}", flush=True); sys.exit(1)
if INVALIDS or not N: print(f"INVALID: {last}", flush=True); sys.exit(3)
print(f"DONE {last}", flush=True)
