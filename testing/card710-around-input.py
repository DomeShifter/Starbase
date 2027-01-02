#!/usr/bin/env python3
"""Card 710: while the cells have the keyboard the page's focus now stays in a hidden text box. What could go wrong around that,
with real keys (xdotool), the real mouse and the system's own clipboard (xclip = another program). Knows nothing of the
repair, so the same run on the version before it tells what changed.
  clipboard  copy, cut, the moving border, Escape; text, a table and a picture from another program; a picture on the sheet
             copied and deleted; the middle button; Ctrl+Z and Ctrl+Y in turn
  moving     Tab, Shift+Tab, Shift+arrows, an arrow held, Page Down, the end of the sheet and back: the page itself never
             moves; the wheel; a letter held; another tab in front and back
  boxes      find bar, F3, F1, a sheet tab's name, formula bar, comment, filter menu, Share, a menu: nothing typed there gets into a cell, and
             the next letter after it does; Share coming while an accent or a word waits
  places     back to Drive, its search box, into another file; an accent there
  accents    a capital with an accent; ^ and Space; ^ waiting, then another tab, another window or a click, over a value
  elsewhere  a word half composed in the text of a Kanban card, then a click (Chromium: only it lets a script compose)
  menus      keys in the frame of the Escape that closes File or Share; an open cell under File; a letter after picking borders
  two        a second person types, puts a row in, or takes the row, column or sheet away, while an accent or a word waits
  reader     what a screen reader is told about the element with the focus
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card710-around-input.py [group ...]
Exit 1 on any FAIL, 3 when a part could not be judged."""
import base64, io, json, os, re, secrets, struct, subprocess, sys, time, zipfile, zlib
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
ALL = ("clipboard", "moving", "boxes", "places", "accents", "elsewhere", "menus", "two", "reader")
GROUPS = [g for g in ALL if g in sys.argv[1:]] or list(ALL)
if set(sys.argv[1:]) - set(ALL): sys.exit(f"unknown: {set(sys.argv[1:]) - set(ALL)}")
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS, INVALIDS = [], []
START = {"A1": "one", "B1": "two", "A2": "three", "B2": "four", "A3": "five", "B3": "six"}


class Invalid(Exception): pass


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what} | " + str(d)[:500], flush=True)
    if not ok: FAILS.append(what)
    return ok


def xdo(*a): subprocess.run(["xdotool", *map(str, a)], check=True)
def key(*k, gap=90): xdo("key", "--delay", gap, *k); time.sleep(0.45)
def type_(t): xdo("type", "--delay", 70, t); time.sleep(0.4)
def window(): return subprocess.run(["xdotool", "getwindowfocus"], capture_output=True, text=True).stdout.strip()
def keyboard(layout): subprocess.run(["setxkbmap", "-layout", layout], check=True); time.sleep(1)


def give(data, kind=None, which="clipboard"):
    """Another program copies this."""
    p = subprocess.Popen(["xclip", "-selection", which, *(["-t", kind] if kind else [])], stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    p.stdin.write(data if isinstance(data, bytes) else data.encode()); p.stdin.close(); time.sleep(0.4)


def taken():
    """What another program would paste."""
    try: r = subprocess.run(["xclip", "-selection", "clipboard", "-o"], capture_output=True, timeout=5)
    except subprocess.TimeoutExpired: return None
    return r.stdout.decode(errors="replace").replace("\r\n", "\n").rstrip("\n")


def png(w=40, h=30):
    raw = b"".join(b"\0" + bytes([200, 30, 90]) * w for _ in range(h))
    part = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))  # noqa: E731
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(raw)) + part(b"IEND", b"")


def main(group):
    with session(browser=B, verify_theme=False) as s:
        c, p = s.ctx, s.page
        shape = {}

        def state(q=None): return json.loads((q or p).evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}

        def run(name, /, q=None, **k):
            r = json.loads((q or p).evaluate(f"async () => await starsheets.wait(starsheets.run({json.dumps(name)},{json.dumps(k)}))"))
            if "err" in r: raise Invalid(f"command {name}: {r}")
            return r.get("ok")

        def wait(f, secs=8):
            end = time.time() + secs
            while time.time() < end:
                try: v = f()
                except Exception as e:  # the page is on its way to another address
                    if not re.search("destroyed|navigat|not defined|starsheets", str(e)): raise
                    v = None
                if v: return v
                time.sleep(0.2)
            return None

        def targets(): return state().get("targets") or {}

        def click(name):
            t = wait(lambda: targets().get(name))
            if not t: raise Invalid(f"no {name}: {[k for k in sorted(targets()) if name.split(':')[0] in k][:60]}")
            p.mouse.move(*t[:2]); time.sleep(0.15); p.mouse.click(*t[:2]); time.sleep(0.7)

        def new(fill=START, ctx=c, name="c710"):
            r = ctx.request.post(s.base + f"/api/new?kind=sheet&name={quote(s.unique(name))}&folder=&token=r{secrets.token_hex(5)}")
            if not r.ok: raise Invalid(f"new sheet: {r.status}")
            fid = r.json()["id"]; open_(fid)
            for a, v in fill.items(): run("cell.set", cell=a, input=v)
            sel("A1"); return fid

        def open_(fid, q=None):
            q = q or p; s.goto(f"/?file={fid}&test", page=q)
            if not wait(lambda: state(q).get("fileId") == fid, 90): raise Invalid("the sheet did not open")
            q.bring_to_front(); q.mouse.click(600, 500); time.sleep(0.8)

        def sel(a, q=None): run("selection.set", q=q, range=a); time.sleep(0.3)

        def cells(q=None):
            st = state(q); was = st.get("selection") or "A1"
            if st.get("typing"): return {"open": st["typing"]["text"]}
            run("selection.set", q=q, range="A1:J60"); got = {a: t for a, t in state(q).get("cells") or [] if t}; run("selection.set", q=q, range=was); return got

        def same(want, what, more=""):
            got = wait(lambda: (cells() == want) and want, 4) or cells()
            return check(got == want, what, got if got != want else more)

        def picture(x0, y0, x1, y1): return p.screenshot(clip={"x": x0, "y": y0, "width": x1 - x0, "height": y1 - y0})

        def around():
            """The top left of the cells, where the border runs."""
            x, y = state()["activeXY"]; return picture(max(0, x - 60), max(0, y - 14), x + 260, y + 90)

        def part(name, f):
            try: f()
            except Exception as e:
                INVALIDS.append(name); print(f"INVALID {name}: {type(e).__name__} {str(e)[:400]}", flush=True)
                try: s.shot("invalid-" + re.sub(r"\W+", "-", name))
                except Exception: pass

        # ---- clipboard
        def copy_cut():
            new(); sel("C1"); calm = around(); sel("A1:B2"); give("before")
            key("ctrl+c"); time.sleep(0.5); s.shot("copied")
            check(taken() == "one\ttwo\nthree\tfour", "Ctrl+C: another program gets the cells", repr(taken())); sel("C1"); check(around() != calm, "the border of a copy shows")
            key("Escape"); time.sleep(0.5); check(around() == calm, "Escape takes the border away"); same(START, "Escape changes nothing"); sel("A1:B2")
            key("ctrl+c"); sel("D1"); key("ctrl+v"); want = {**START, "D1": "one", "E1": "two", "D2": "three", "E2": "four"}; same(want, "Ctrl+V beside it")
            key("ctrl+z"); same(START, "Ctrl+Z takes the paste back"); key("ctrl+y"); same(want, "Ctrl+Y puts it back"); key("ctrl+z"); key("ctrl+shift+z"); same(want, "Ctrl+Shift+Z puts it back")
            key("ctrl+z"); same(START, "and back again")
            sel("A3:B3"); key("ctrl+x"); check(taken() == "five\tsix", "Ctrl+X: another program gets the cells", repr(taken())); sel("D3"); key("ctrl+v")
            same({**{k: v for k, v in START.items() if k not in ("A3", "B3")}, "D3": "five", "E3": "six"}, "Ctrl+X and Ctrl+V move the cells")

        def from_outside():
            new({}); give("eins\tzwei\ndrei\tvier"); key("ctrl+v"); same({"A1": "eins", "B1": "zwei", "A2": "drei", "B2": "vier"}, "a table from another program")
            sel("D1"); give("élan ñu"); key("ctrl+v"); same({"A1": "eins", "B1": "zwei", "A2": "drei", "B2": "vier", "D1": "élan ñu"}, "a text from another program")
            sel("D3"); give("<b>fett</b>", "text/html"); key("ctrl+v"); check(cells().get("D3") == "fett", "rich text from another program", cells())
            sel("F1"); key("F2"); give("in the cell"); key("ctrl+v", "Return"); check(cells().get("F1") == "in the cell", "a text into an open cell", cells())
            sel("G1"); type_("w"); give("ide"); key("ctrl+v", "Return"); check(cells().get("G1") == "wide", "a text behind a letter just typed", cells())
            was = cells(); sel("H5"); give("primary", which="primary"); p.mouse.click(*state()["activeXY"], button="middle"); time.sleep(0.8)
            check(cells() == was, "the middle button on a cell pastes nothing", cells())

        def pictures():
            fid = new({"A1": "one"})
            def drawings():
                time.sleep(1); wait(lambda: state().get("saved"), 20); r = c.request.get(s.base + f"/api/files/{fid}")
                if not r.ok: raise Invalid(f"download {r.status}")
                z = zipfile.ZipFile(io.BytesIO(r.body())); return sum(len(re.findall(rb"<xdr:pic[ >]", z.read(n))) for n in z.namelist() if "drawings/drawing" in n)
            sel("C3"); before = json.dumps(state().get("cell")); calm = around(); give(png(), "image/png"); key("ctrl+v"); time.sleep(1.5); s.shot("picture-in-cell")
            check(around() != calm, "a picture from another program shows in the cell", state().get("cell")); inside = cells(); print("NOTE cells with a picture:", str(inside)[:200], before != json.dumps(state().get("cell")), flush=True)
            sel("C3"); key("ctrl+c"); sel("C6"); calm = around(); key("ctrl+v"); time.sleep(1); check(around() != calm, "a picture in a cell copied to another cell", str(cells())[:200])
            sel("C6"); key("Delete"); time.sleep(0.6); check(around() == calm, "Delete empties the cell with the picture", str(cells())[:200])
            sel("E10"); x, y = state()["activeXY"]; sel("A1"); run("insert.picture", base64=base64.b64encode(png(120, 80)).decode(), at="E10"); time.sleep(1)
            if drawings() != 1: raise Invalid("no picture on the sheet to begin with")
            p.mouse.click(x, y + 20); time.sleep(0.6); s.shot("picture-chosen"); key("ctrl+c"); key("ctrl+v"); time.sleep(0.8); check(drawings() == 2, "a picture on the sheet copied with Ctrl+C, Ctrl+V", drawings())
            key("Delete"); check(drawings() == 1, "Delete takes the chosen picture away", drawings()); key("ctrl+z"); check(drawings() == 2, "Ctrl+Z brings it back", drawings())
            key("Escape"); p.mouse.click(300, 700); time.sleep(0.4); type_("x"); key("Return"); check("x" in cells().values(), "after it a letter goes in the chosen cell", str(cells())[:200])

        def undo_turns():
            new({}); 
            for w in ("aa", "bb", "cc"): type_(w); key("Return")
            for want in ({"A1": "aa", "A2": "bb"}, {"A1": "aa"}, {}): key("ctrl+z"); same(want, f"Ctrl+Z, {len(want)} left")
            key("ctrl+z"); same({}, "Ctrl+Z with nothing left types nothing")
            for want in ({"A1": "aa"}, {"A1": "aa", "A2": "bb"}): key("ctrl+y"); same(want, f"Ctrl+Y, {len(want)} back")

        # ---- moving
        def still(what):
            at = p.evaluate("() => [scrollX, scrollY, document.documentElement.scrollLeft, document.documentElement.scrollTop, document.body.scrollLeft, document.body.scrollTop, document.querySelector('canvas').getBoundingClientRect().left, document.querySelector('canvas').getBoundingClientRect().top]")
            check(not any(at), f"the page itself has not moved: {what}", at)

        def moving():
            new(); st = lambda k="active": state().get(k)  # noqa: E731
            who = p.evaluate("document.activeElement.tagName"); key("Tab", "Tab"); check(st() == "C1", "Tab goes right", st()); key("shift+Tab"); check(st() == "B1", "Shift+Tab goes left", st())
            check(p.evaluate("document.activeElement.tagName") == who and p.evaluate("document.hasFocus()"), "the browser keeps the focus in the page", who)
            sel("A1"); key("shift+Right", "shift+Down"); check(st("selection") == "A1:B2", "Shift+arrows select", st("selection"))
            sel("A1"); key("ctrl+Down"); check(st() == "A3", "Ctrl+Down goes to the last value", st()); key("ctrl+a"); check(":" in (st("selection") or ""), "Ctrl+A selects", st("selection"))
            sel("A1"); xdo("keydown", "Down"); time.sleep(2); xdo("keyup", "Down"); time.sleep(0.8); n = int(re.sub(r"\D", "", st()))
            check(n > 15 and not st("typing"), "an arrow held moves on", st()); at = st(); time.sleep(0.6); check(st() == at, "and stops when it is let go", st()); still("down")
            xdo("keydown", "Right"); time.sleep(2.5); xdo("keyup", "Right"); time.sleep(0.8); still("right"); check(not st("typing"), "still no cell open", st())
            key("Next", "Next", "Next"); still("Page Down"); check(int(re.sub(r"\D", "", st())) > n, "Page Down goes down", st())
            key("ctrl+End"); still("Ctrl+End"); sel("Z1000"); time.sleep(0.5); still("the last row"); type_("z"); still("an open cell at the end"); key("Escape"); key("ctrl+Home"); check(st() == "A1", "Ctrl+Home", st()); still("Ctrl+Home")
            y = st("activeXY"); p.mouse.move(600, 500); p.mouse.wheel(0, 600); time.sleep(1); after = st("activeXY"); check(after is None or after[1] < y[1], "the wheel scrolls the cells", (y, after)); still("the wheel"); p.mouse.wheel(0, -900); time.sleep(0.8)
            sel("D1"); xdo("keydown", "x"); time.sleep(1.2); xdo("keyup", "x"); time.sleep(0.5); t = (st("typing") or {}).get("text") or ""; check(len(t) > 3 and set(t) == {"x"}, "a letter held repeats", t); key("Escape")
            sel("A1:B2"); key("Delete"); same({"A3": "five", "B3": "six"}, "Delete empties the selection"); key("ctrl+z"); same(START, "Ctrl+Z brings it back"); sel("A1"); key("BackSpace"); same({k: v for k, v in START.items() if k != "A1"}, "Backspace empties a cell"); key("ctrl+z")
            sel("A1"); key("F2"); t = st("typing"); check(t and t["text"] == "one" and t["caret"] == 3, "F2 opens it with the cursor at the end", t); key("Left", "x", "Return"); check(cells().get("A1") == "onxe", "an arrow in the open cell moves the cursor", cells()); key("ctrl+z")
            ours = window(); q = c.new_page(); q.goto(s.base + "/healthz"); q.bring_to_front(); time.sleep(1); p.bring_to_front(); q.close(); xdo("windowfocus", ours); time.sleep(1); sel("D2"); type_("back"); key("Return"); same({**START, "D2": "back"}, "another tab in front and back, then typing")
            p.evaluate("() => { document.activeElement.blur(); }"); time.sleep(0.4); p.mouse.click(*st("activeXY")); type_("again"); key("Return"); check("again" in cells().values(), "after the page lost its focus a click brings it back", cells())

        # ---- boxes
        def boxes():
            new({**START, "A6": "two words"}); sel("D1"); names = set(targets())
            def after(what, cell):
                """The next letters go in the active cell, and nothing else changed."""
                key("Escape"); key("Escape"); sel(cell); type_("ok"); key("Return"); want[cell] = "ok"; same(dict(want), f"after {what} the cells take letters, and only those")
            want = {**START, "A6": "two words"}
            key("ctrl+f"); type_("two"); check(wait(lambda: state().get("active") in ("B1", "A6")), "Ctrl+F finds", state().get("active")); one = state()["active"]; key("Return"); check(wait(lambda: state()["active"] != one), "Enter goes to the next", state()["active"])
            key("Escape"); type_("dos"); at = state()["active"]; key("Return"); want[at] = "dos"; same(dict(want), "Escape, and letters go in the match")
            sel("D9"); key("F3"); check("find:box" in targets(), "F3 opens the find bar", sorted(set(targets()) - names)[:8]); after("F3", "D2")
            key("F1"); time.sleep(0.8); p.bring_to_front(); time.sleep(0.4); st = state(); print("NOTE F1:", st.get("about"), (st.get("cmdsearch") or {}).get("open"), sorted(set(targets()) - names)[:8], flush=True); type_("sum"); after("F1", "D3")
            tab = targets().get("tab:Sheet1") or targets().get("Sheet1") or [140, 885]; p.mouse.dblclick(*tab[:2]); time.sleep(0.7); key("ctrl+a"); type_("Prices"); key("Return"); check(wait(lambda: state().get("sheet") == "Prices"), "a sheet tab renamed", (state().get("sheet"), tab)); after("renaming a tab", "D4")
            x0, y0, x1, y1 = state()["formulaBar"]; sel("D5"); p.mouse.click(x0 + 80, (y0 + y1) / 2); time.sleep(0.5); type_("=1+1"); key("Return"); check(cells().get("D5") == "=1+1", "the formula bar", cells()); want["D5"] = "=1+1"; after("the formula bar", "D6")
            sel("A1"); key("ctrl+alt+m"); type_("which one?"); click("Comment"); sel("A1"); check(((state().get("cell") or {}).get("comment") or {}).get("text") == "which one?", "a comment", (state().get("cell") or {}).get("comment")); after("a comment", "D7")
            sel("A2"); key("ctrl+alt+m"); type_("half"); p.mouse.click(650, 560); time.sleep(0.5); after("a comment left half", "D8")
            run("data.filter", range="A1:B3"); sel("A1"); x, y = state()["activeXY"]; was = set(targets()); hit = None
            for dx in (38, 42, 34, 46, 30):
                p.mouse.click(x + dx, y); time.sleep(0.8)
                if len(set(targets()) - was) > 3: hit = dx; break
            if hit is None: raise Invalid(f"the filter menu did not open: {sorted(set(targets()) - was)}")
            s.shot("filter"); type_("thr"); check(not state().get("typing"), "letters over a filter menu open no cell", state().get("typing")); key("Escape"); after("a filter menu", "E1")
            names = set(targets()); click("Share"); if_open = wait(lambda: state().get("share"), 6); check(if_open, "Share opens", str(state().get("share"))[:80]); type_("bo"); check(not state().get("typing"), "letters over Share open no cell", state().get("typing")); s.shot("share"); after("Share", "E2")
            click("File"); type_("q"); check(not state().get("typing"), "a letter over the File menu opens no cell", state().get("typing")); after("the File menu", "E3")
            sel("A1"); click("File"); key("Delete"); same(dict(want), "Delete over the File menu leaves the value"); after("Delete over a menu", "E6")
            # A dialog that comes by itself while a letter waits: the page is told what became of it.
            told = lambda: json.dumps([state().get("arrived"), state().get("message"), state().get("bar")], ensure_ascii=False)  # noqa: E731
            cdp = c.new_cdp_session(p) if B == "chromium" else None
            for how in ["accent"] + (["word"] if cdp else []):
                keyboard("fr")
                try:
                    sel("E7")
                    if how == "accent": xdo("key", "34")
                    else: cdp.send("Input.imeSetComposition", {"text": "にほ", "selectionStart": 2, "selectionEnd": 2})
                    time.sleep(0.4); run("panel:share"); opened = wait(lambda: state().get("share"), 6); check(opened, f"Share comes while the {how} waits")
                    if how == "accent": xdo("key", "e")
                    else: cdp.send("Input.insertText", {"text": "日本"})
                    time.sleep(0.8); word = "日本" if how == "word" else "ê"; check(not state().get("typing"), f"the {how} opens no cell under Share", state().get("typing"))
                    key("Escape"); time.sleep(0.6); said = told(); print("NOTE", how, "under Share, told:", said[:300], flush=True); s.shot(f"under-share-{how}")
                    check(word in said, f"the {how} is named in the message", said[:300])
                    same(dict(want), f"the {how} under Share is in no cell")
                finally: keyboard("us")
                after(f"the {how} under Share", "E7" if how == "accent" else "E8")
            sel("E4"); p.mouse.click(*state()["activeXY"], button="right"); time.sleep(0.6); check(not state().get("typing"), "a right-click opens no cell"); key("Escape"); after("a right-click", "E4")
            key("Escape"); sel("A1:B2"); sel("E5"); run("home.bold"); after("a command", "E5")

        # ---- menus
        def menus():
            new(); want = dict(START)
            p.evaluate("""() => { window.__f = 0; window.__k = []; const t = () => { window.__f++; requestAnimationFrame(t); }; requestAnimationFrame(t);
                window.addEventListener('keydown', e => window.__k.push([e.key, window.__f]), true); }""")
            def burst(*keys):
                """The page is busy while the keys come, so one frame gets them all."""
                p.evaluate("() => { window.__k = []; setTimeout(() => { const end = performance.now() + 1200; while (performance.now() < end); }, 30); }")
                time.sleep(0.3); xdo("key", "--delay", 40, *keys); time.sleep(1.8); got = p.evaluate("window.__k")
                if [k for k, _ in got] != list(keys) or len({f for _, f in got}) != 1: raise Invalid(f"not one frame: {got}")
            def typed(cell, value, what):
                t = (state().get("typing") or {}).get("text"); key("Return"); want[cell] = value
                if not same(dict(want), what, t): key("Escape", "Escape"); want.clear(); want.update(cells()); print("NOTE the cell held", t, flush=True)
            sel("D1"); click("File"); burst("9", "Escape", "1", "2", "3"); typed("D1", "123", "typed in the frame of the Escape that closes File")
            sel("D2"); click("Share"); wait(lambda: state().get("share"), 6); time.sleep(1); burst("Escape", "1", "2", "3"); check(not state().get("share"), "control: Share is closed"); typed("D2", "123", "typed in the frame of the Escape that closes Share")
            if state().get("share"): key("Escape", "Escape")  # main before this: still there
            if state().get("share"): raise Invalid("Share does not close")
            sel("D3"); type_("ab"); click("File"); print("NOTE File over an open cell:", state().get("typing"), flush=True); type_("c"); print("NOTE and a letter:", state().get("typing"), flush=True)
            key("Escape"); t = (state().get("typing") or {}).get("text") or ""; check(t.startswith("ab"), "an open cell keeps its words when File opens and closes over it", t); type_("d"); typed("D3", "abd", "and typing goes on in it")
            at = targets().get("toolbar:borders") or [795.7, 92.0]  # a version that does not name it: where it stood in this window
            print("NOTE borders button", at, flush=True); sel("D5"); p.mouse.click(*at[:2]); time.sleep(0.8); got = {k: v for k, v in targets().items() if k.startswith("borders:")}
            outer = got.get("borders:Outer borders") or [at[0] + 5, at[1] + 40]; print("NOTE", outer, len(got), flush=True); p.mouse.click(*outer[:2]); time.sleep(0.6); type_("5x"); s.shot("borders"); typed("D5", "5x", "letters after picking borders, the menu still open")
            key("Escape"); sel("D6"); type_("ok"); typed("D6", "ok", "and after the borders are closed")

        # ---- places
        def places():
            two = new({}, name="c710b"); r = c.request.get(s.base + f"/api/files/{two}/info"); new(START)
            key("Escape"); boxes_ = state().get("bar_boxes") or {}; logo = next((v for k, v in boxes_.items() if "logo" in k.lower()), None)
            if not logo: raise Invalid(f"no logo: {boxes_}")
            at = [(logo[0] + logo[2]) / 2, (logo[1] + logo[3]) / 2] if len(logo) == 4 else logo[:2]; print("NOTE logo", logo, r.status, flush=True)
            p.mouse.click(*at); time.sleep(0.8); t = targets(); d = t.get("bar:app:drive") or t.get("Drive") or [77, 110]; p.mouse.click(*d[:2])
            def hook(what):  # a page opened by the app itself has no test hook: load its own address again with it
                time.sleep(3); there = p.evaluate("[location.pathname + location.search, typeof window.starsheets]"); print("NOTE", what, there, flush=True)
                if there[1] == "undefined": s.goto(there[0] + ("&" if "?" in there[0] else "?") + "test", page=p); p.bring_to_front()
            hook("Drive")
            if not wait(lambda: state().get("screen") == "home", 20): s.shot("logo"); raise Invalid(f"Drive did not open: {state().get('screen')}")
            time.sleep(1.5); told = p.evaluate("[window.__ssText ?? 0, document.activeElement.tagName]"); check(told[0] == 0, "in Drive no text goes to a cell", told)
            p.mouse.click(500, 32); time.sleep(0.6); box = p.evaluate("document.activeElement.tagName"); keyboard("fr")
            try: xdo("key", "--delay", 90, "34", "e", "t"); time.sleep(0.6)
            finally: keyboard("us")
            find = json.dumps(state().get("home") or {}, ensure_ascii=False); check("êt" in find, "an accent in Drive's search box", (box, re.findall(r'"[^"]*(?:search|query)[^"]*": "[^"]{0,20}"', find)[:5])); s.shot("drive")
            key("ctrl+a", "BackSpace", "Escape"); time.sleep(1.5)
            s.goto(f"/?file={two}&test", page=p); p.bring_to_front()  # by its address: Drive loads a page of its own for it too
            if not wait(lambda: state().get("fileId") == two, 40): s.shot("other"); raise Invalid(f"the other file did not open: {state().get('fileId')}")
            time.sleep(1.5); type_("zz"); key("Return"); same({"A1": "zz"}, "the other file takes letters at once, without a click")
            keyboard("fr")
            try: xdo("key", "--delay", 90, "34", "e", "t", "Return"); time.sleep(0.6)
            finally: keyboard("us")
            check(cells().get("A2") == "êt", "and an accent as the first letter", cells())

        # ---- accents
        def accents():
            new(START); keyboard("fr")
            try:
                sel("D1"); xdo("key", "--delay", 90, "34", "shift+e", "t", "Return"); time.sleep(0.6); check(cells().get("D1") == "Êt", "a capital with an accent", cells().get("D1"))
                sel("F20"); xdo("key", "34"); time.sleep(0.2); xdo("keydown", "shift"); time.sleep(0.2); xdo("key", "e"); time.sleep(0.1); xdo("keyup", "shift"); xdo("key", "Return"); time.sleep(0.6); check(cells().get("F20") == "Ê", "the same, Shift held first", cells().get("F20"))
                sel("D3"); xdo("key", "--delay", 90, "34", "space", "x", "Return"); time.sleep(0.6); check(cells().get("D3") == "^x", "^ and Space", cells().get("D3"))
                want = cells()
                def leaves(what, f):
                    sel("A1"); xdo("key", "34"); time.sleep(0.4); f(); time.sleep(0.8); o = state().get("typing"); p.mouse.click(700, 600); time.sleep(0.6)
                    got = cells(); check(not o and got == want, f"^ waiting, then {what}: the value stays", (o, got)); key("Escape"); sel("E9"); xdo("key", "--delay", 90, "34", "e", "Return"); time.sleep(0.6); check(cells().get("E9") == "ê", f"after {what} an accent goes in", cells()); run("cell.set", cell="E9", input="")
                def tab():
                    ours = window(); q = c.new_page(); q.goto(s.base + "/healthz"); q.bring_to_front(); time.sleep(1); p.bring_to_front(); q.close(); xdo("windowfocus", ours)
                def other_window():
                    w = subprocess.Popen(["xmessage", "-geometry", "200x60+5+5", "other"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL); time.sleep(1)
                    try:
                        ours = subprocess.run(["xdotool", "getwindowfocus"], capture_output=True, text=True).stdout.strip(); other = subprocess.run(["xdotool", "search", "--name", "xmessage"], capture_output=True, text=True).stdout.split()
                        if not other: raise Invalid("no other window")
                        xdo("windowfocus", other[-1]); time.sleep(1); seen = p.evaluate("document.hasFocus()"); xdo("windowfocus", ours); print("NOTE the page had the focus meanwhile:", seen, flush=True)
                    finally: w.kill()
                leaves("a click", lambda: p.mouse.click(700, 500)); leaves("another tab", tab)
                try: leaves("another window", other_window)
                except FileNotFoundError: print("SKIPPED another window: no xmessage here", flush=True)
            finally: keyboard("us")

        # ---- elsewhere
        def elsewhere():
            if B != "chromium": print("SKIPPED elsewhere: only Chromium lets a script make a composition", flush=True); return
            r = c.request.post(s.base + f"/api/new?kind=board&name={quote(s.unique('c710k'))}&folder=&token=r{secrets.token_hex(5)}"); api = f"{s.base}/api/files/{r.json()['id']}"
            g = c.request.get(api); b = g.json(); b["columns"] = [{"name": "To do", "limit": None, "cards": [{"uid": 1, "title": "one", "number": 1, "description": "", "label": "", "due": "", "checklist": []}]}]
            if not c.request.put(api, data=json.dumps(b), headers={**J, "If-Match": g.headers["etag"].strip('"')}).ok: raise Invalid("board")
            s.goto(f"/?test=&board={api.rsplit('/', 1)[1]}", page=p); p.bring_to_front()
            text = lambda: c.request.get(api).json()["columns"][0]["cards"][0]["description"]  # noqa: E731
            click("kanban:expand:0:0"); box = "kanban:card-description"; click(box); type_("the "); cdp = c.new_cdp_session(p)
            cdp.send("Input.imeSetComposition", {"text": "wo", "selectionStart": 2, "selectionEnd": 2}); time.sleep(0.4); x, y = targets()[box][:2]; s.shot("kanban-composing")
            p.mouse.click(x, y); time.sleep(0.6); type_("x"); s.shot("kanban"); key("Escape"); time.sleep(3); got = text()
            check("the " in got and "wo" in got and "x" in got, "a Kanban card's text: half a word and a click in it keep the word", got)

        # ---- two people
        def two():
            nonlocal p
            fid = new({"C1": "c"}); r = c.request.post(s.base + f"/api/files/{fid}/sharing", headers=J, data=json.dumps({"people": {"bob": "edit"}}))
            if not r.ok: raise Invalid(f"share {r.status}")
            cb = s.browser.new_context(viewport={"width": 1200, "height": 800}); cb.add_init_script(_store_js(False)); _login(cb, s.base, "bob", "bobspassword"); q = cb.new_page()
            open_(fid, q)
            if B == "firefox": old = p; p = c.new_page(); open_(fid); s.page = p; old.close()  # Bob has a window of his own there, and the newest one gets the keys
            p.bring_to_front(); time.sleep(0.5)
            sel("J1"); type_("ab"); key("Return")
            if cells().get("J1") != "ab": raise Invalid("typed letters do not reach the page")
            run("cell.set", cell="J1", input="")
            if not wait(lambda: state().get("peers") and state(q).get("peers"), 30): raise Invalid("the two do not see each other")
            keyboard("fr")
            cdp = c.new_cdp_session(p) if B == "chromium" else None

            def gone():
                """The cell a word was begun in goes away: the word is not written into the one that is there now."""
                for how in ["accent"] + (["word"] if cdp else []):
                    for what, name, k in (("row", "home.deleteRows", {"rows": "21:21"}), ("column", "home.deleteColumns", {"cols": "C:C"}), ("cell by a drag", "range.move", {"range": "C21", "to": "G23", "overwrite": True}), ("sheet", "home.deleteSheet", {})):
                        if what == "sheet": run("home.insertSheet", name="Gone " + how); sel("C21")
                        else:
                            for a in ("C20", "C21", "C22", "D21"): run("cell.set", cell=a, input="keep " + a)
                            sel("C21")
                        if not wait(lambda: len(state(q).get("sheets") or []) == len(state().get("sheets") or []), 10): raise Invalid("Bob does not have the sheet")
                        if what == "sheet": run("sheet.activate", q=q, sheet=len(state(q)["sheets"]) - 1)
                        time.sleep(0.6)
                        if how == "accent": xdo("key", "34")
                        else: cdp.send("Input.imeSetComposition", {"text": "にほ", "selectionStart": 2, "selectionEnd": 2})
                        time.sleep(0.4); run(name, q=q, **k); time.sleep(1.5); was = p.evaluate("window.__ssPlace")
                        if how == "accent": xdo("key", "e")
                        else: cdp.send("Input.insertText", {"text": "日本"})
                        time.sleep(0.8); open_now = state().get("typing"); key("Return"); time.sleep(0.8); key("Escape"); got = cells()  # Enter opens a cell with a value
                        check(not open_now and not set(got.values()) & {"e", "ê", "^", "日本", "にほ"}, f"Bob takes the {what} away while the {how} waits: it goes nowhere", (open_now, got, was, state().get("bar") or state().get("message")))
                        s.shot(f"gone-{what}-{how}")
                        if what != "sheet": check(all(("keep " + a) in got.values() for a in {"row": ("C20", "C22"), "column": ("D21",)}.get(what, ("C20", "C21", "C22", "D21"))), f"and the cells around it keep their values: {what}, {how}", got)
                        sel("H1"); xdo("key", "--delay", 90, "34", "e", "t", "Return"); time.sleep(0.6); check(cells().get("H1") == "êt", f"and the next accent goes in: {what}, {how}", cells().get("H1")); run("cell.set", cell="H1", input="")
                        if what != "sheet": run("edit.clearContents", range="A19:H23")
            try:
                sel("A4"); xdo("key", "34"); time.sleep(0.3); run("cell.set", q=q, cell="B1", input="bob")
                time.sleep(1.5); xdo("key", "--delay", 90, "e", "t", "Return"); time.sleep(0.8)
                same({"C1": "c", "B1": "bob", "A4": "êt"}, "Bob types while the accent waits")
                sel("A6"); xdo("key", "34"); time.sleep(0.3); run("home.insertRows", q=q, rows="1:1"); time.sleep(1.5); xdo("key", "--delay", 90, "e", "t", "Return"); time.sleep(0.8)
                a = wait(lambda: {k: v for k, v in cells().items() if v == "êt"} == {"A5": "êt", "A7": "êt"} and cells(), 4); check(a, "Bob puts a row in above while the accent waits: it stays in the same row", cells())
                time.sleep(1); check(cells(q) == cells(), "both see the same", (cells(q), cells()))
                gone()
                sel("E1"); sel("A9"); xdo("key", "--delay", 70, *"werk"); run("cell.set", q=q, cell="E9", input="b2"); xdo("key", "--delay", 70, *"tag", "Return"); time.sleep(0.8); check(cells().get("A9") == "werktag", "Bob types while a word is typed", cells())
            finally: keyboard("us"); cb.close()

        # ---- screen reader
        def reader():
            new(); el = p.evaluate("() => { const a = document.activeElement; return { tag: a.tagName, id: a.id, role: a.getAttribute('role'), label: a.getAttribute('aria-label'), hidden: a.getAttribute('aria-hidden'), complete: a.getAttribute('autocomplete'), spell: a.spellcheck, title: a.title }; }")
            print("NOTE focus:", json.dumps(el), flush=True)
            if B == "chromium":
                cdp = c.new_cdp_session(p); nodes = cdp.send("Accessibility.getFullAXTree")["nodes"]
                print("NOTE tree:", [(n["role"]["value"], (n.get("name") or {}).get("value"), (n.get("value") or {}).get("value")) for n in nodes if not n.get("ignored")][:12], flush=True)
            check(el["tag"] == "CANVAS" or el["label"], "a text box with the focus has a name", el)

        parts = {"clipboard": [("copy and cut", copy_cut), ("from another program", from_outside), ("pictures", pictures), ("undo in turns", undo_turns)], "moving": [("moving", moving)], "boxes": [("boxes", boxes)], "menus": [("menus", menus)], "places": [("places", places)], "accents": [("accents", accents)], "elsewhere": [("elsewhere", elsewhere)], "two": [("two people", two)], "reader": [("screen reader", reader)]}
        for name, f in parts[group]: part(name, f)


for g in GROUPS:
    try: main(g)
    except Exception as e: INVALIDS.append(g); print(f"INVALID setup {g}: {type(e).__name__} {str(e)[:400]}", flush=True)
print(f"DONE browser={B} FAILED: {FAILS} INVALID: {INVALIDS}", flush=True)
sys.exit(1 if FAILS else 3 if INVALIDS else 0)
