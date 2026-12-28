#!/usr/bin/env python3
"""Card 648, real input: every press of Print has an answer, in Sheets, Docs and Slides.
Kit form, one browser per run (SBK_BASE / SBK_BROWSER). The browser's popup blocker is on (Playwright turns it off).
What counts as an answer: the browser was asked to print the PDF frame, a tab opened, or the message with Open. The
print window itself is the browser's own and in no page picture, so the pictures here are of the whole screen."""
import base64, json, os, re, subprocess, sys, time, zlib

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import playwright.sync_api as P  # noqa: E402
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
BR = os.environ.get("SBK_BROWSER") or "chromium"
WORDS = "The browser blocked the tab with the pages to print"
PRINT = (200, 150)  # Docs' Print page is the engine's canvas and has no named targets

launch = P.BrowserType.launch
def with_blocker(self, **k):  # noqa: E302
    if BR == "chromium": k["ignore_default_args"] = ["--disable-popup-blocking"]
    else: k["firefox_user_prefs"] = {"dom.disable_open_during_load": True, "pdfjs.disabled": False}
    return launch(self, **k)
P.BrowserType.launch = with_blocker  # noqa: E305

# Counts what the page asks of the browser. __hold: a PDF's frame starts to load that many ms later. __refuse: the browser won't print a frame; __block: it opens no tab.
# __quiet: the print window doesn't come up, so the keys go on to the page.
# "A minute later" is 3 seconds here.
SPY = """(() => { if (window !== top || window.__n) return;
 const n = window.__n = { pdfs: 0, asked: 0, tabs: 0, blocked: 0 }, live = window.__live = new Set();
 const st = window.setTimeout; window.setTimeout = (f, ms, ...r) => st.call(window, f, ms === 60000 ? 3000 : ms, ...r);
 const wo = window.open; window.open = (...a) => { const w = window.__block ? null : wo.apply(window, a); n[w ? 'tabs' : 'blocked']++; return w; };
 const d = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'contentWindow');
 Object.defineProperty(HTMLIFrameElement.prototype, 'contentWindow', { configurable: true, get() { const w = d.get.call(this);
   if (!w || !this.src.startsWith('blob:')) return w;
   return new Proxy({}, { get(_, k) { if (k === 'print') return () => { if (window.__refuse) throw new Error('refused'); if (!window.__quiet) w.print(); n.asked++; };
     const v = w[k]; return typeof v === 'function' ? v.bind(w) : v; } }); } });
 const s = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'src');
 Object.defineProperty(HTMLIFrameElement.prototype, 'src', { configurable: true, get() { return this.__src || s.get.call(this); }, set(u) {
   if (!window.__hold || !u.startsWith('blob:')) return s.set.call(this, u);
   this.__src = u; st.call(window, () => { if (this.isConnected) s.set.call(this, u); }, window.__hold); } });
 const co = URL.createObjectURL, ro = URL.revokeObjectURL;
 URL.createObjectURL = b => { const u = co.call(URL, b); if (b.type === 'application/pdf') { live.add(u); n.pdfs++; const r = new FileReader(); r.onload = () => { window.__last = r.result.split(',')[1]; }; r.readAsDataURL(b); } return u; };
 URL.revokeObjectURL = u => { live.delete(u); return ro.call(URL, u); };
})()"""
FIND = "async w => { for (const u of window.__live) if ((await (await fetch(u)).text()).includes(w)) return true; return false }"
res = {}


def pdf_words(pdf):
    """The text in a PDF of Sheets, code by code through /ToUnicode (as in card671-pdf-fonts-input.py)."""
    every = {}
    for m in re.finditer(rb"\n(\d+) 0 obj\n(.*?)(?:stream\n(.*?)\nendstream\n?)?\nendobj", b"\n" + pdf, re.S):
        data = m[3] or b""
        every[int(m[1])] = (m[2], zlib.decompress(data) if data and b"FlateDecode" in m[2] else data)
    fonts = {}
    for name, number in set(re.findall(rb"/([EP]\d+) (\d+) 0 R", pdf)):
        table = every[int(re.search(rb"/ToUnicode (\d+)", every[int(number)][0])[1])][1]
        fonts[name] = {int(a, 16): bytes.fromhex(b.decode()).decode("utf-16-be") for a, b in re.findall(rb"\n<([0-9A-F]+)> <([0-9A-F]+)>(?=\n)", table) if set(a + b) != set(b"0F")}
    text = ""
    for _, content in every.values():
        for piece in re.findall(rb"BT\n(.*?)ET", content, re.S):
            for name, strings in re.findall(rb"/([EP]\d+) [\d.]+ Tf|(\[.*?\]) TJ", piece):
                if name: font, digits = fonts[name], 2 if name[:1] == b"P" else 4
                for codes in re.findall(rb"<([0-9A-F]+)>", strings):
                    text += "".join(font.get(int(codes[i:i + digits], 16), "?") for i in range(0, len(codes), digits))
            text += "\n"
    return text


def screen(name):
    from PIL import ImageGrab
    ImageGrab.grab(xdisplay=os.environ["DISPLAY"]).save(f"shots/{BR}-{name}.png")


class Page:
    def __init__(self, s, app):
        self.s, self.app = s, app
        s.ctx.add_init_script(SPY)
        with s.setup():
            s.sign_in(); s.open(app); time.sleep(3)
            if app == "docs": s.hook("text.insert", text="Print me")
            if app == "sheets": s.hook("range.setValues", range="A1", values=[["Print me"]], parse=False)
            time.sleep(1.5)

    def js(self, what): return self.s.pg.evaluate(what)
    def n(self): return self.js("window.__n")
    def frames(self): return self.js("[...document.querySelectorAll('iframe')].filter(f => f.src.startsWith('blob:')).length")
    def words(self): return pdf_words(base64.b64decode(self.js("window.__last") or ""))
    def live(self): return self.js("window.__live.size")
    def flags(self, refuse, block): self.js(f"window.__refuse = {json.dumps(refuse)}; window.__block = {json.dumps(block)}")
    def wait(self, key, secs=15): return bool(self.s.wait_for(lambda: self.n()[key] > 0, secs=secs, every=0.25))

    def menu_print(self):
        have = self.s.snapshot().get("targets") or {}
        self.s.click_text("menu:File" if "menu:File" in have else "File"); time.sleep(0.8)
        have = self.s.snapshot().get("targets") or {}
        self.s.click_text("item:Print" if "item:Print" in have else "Print", settle=0.2)

    def docs_print(self, twice=False):
        self.s.key("ctrl+p", settle=2.0)
        self.s.click_xy(*PRINT, name="Print", settle=0.12)
        if twice: self.s.click_xy(*PRINT, name="Print again", settle=0.1)

    def button(self):
        have = self.s.snapshot().get("targets") or {}
        return next((k for k in ("message-bar:action", "share: undo") if k in have), None)

    def blocked(self, press, what):
        """The tab is blocked: the message, its button, the tab, and nothing left."""
        s = self.s
        self.flags(True, True); press(); time.sleep(4)
        screen(f"{self.app}-blocked")
        button = self.button()
        res[f"{what}: a message with a button when the tab is blocked"] = bool(button) and self.n()["blocked"] == 1
        if not button: return
        s.pg.evaluate("window.__block = false")
        s.click_text(button, settle=0.2)
        res[f"{what}: Open opens the PDF"] = self.wait("tabs", 8)
        time.sleep(1.5); screen(f"{self.app}-opened"); time.sleep(3.5)
        # "A minute" has gone by: the tab can still be loaded again.
        res[f"{what}: the tab keeps its PDF, and only that is left"] = (self.live(), self.frames()) == (1, 0) and s.pg.evaluate(FIND, "%PDF")


def sheets():
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets")
        s.key("ctrl+p", settle=0.15); s.key("ctrl+p", settle=0.1)
        res["sheets: ctrl+p asks the browser to print"] = p.wait("asked")
        time.sleep(5); screen("sheets-print")  # its address was given back meanwhile: the print window still has the page
        print("  sheets, two quick presses:", p.n(), "frames", p.frames(), "pdfs kept", p.live(), flush=True)
        res["sheets: two quick presses are one print"] = (p.n()["pdfs"], p.n()["asked"], p.n()["tabs"]) == (1, 1, 0)
        res["sheets: the PDF is given back"] = p.live() == 0
        if len(s.ctx.pages) == 1:
            s.key("Escape", settle=1.5)
            with s.setup(): s.hook("selection.set", range="B3")
            subprocess.run(["xdotool", "type", "--delay", "60", "half"]); time.sleep(0.5)
            before = p.n()["asked"]
            s.key("ctrl+p", settle=0.1)
            res["sheets: ctrl+p in an open cell prints"] = bool(s.wait_for(lambda: p.n()["asked"] > before, secs=8, every=0.25))
            # Also says that the keyboard was the page's again after the print window.
            res["sheets: with what was typed"] = "half" in p.words() and "Print me" in p.words()
            time.sleep(1.5); screen("sheets-half")
            res["sheets: one frame at most"] = p.frames() <= 1
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets")
        # The sheet is changed while the first PDF still loads: the new pages print, not the old ones.
        p.js("window.__hold = 2500"); s.key("ctrl+p", settle=0.3)
        with s.setup(): s.hook("range.setValues", range="A1", values=[["Second words"]], parse=False)
        s.key("ctrl+p", settle=0.1)
        p.wait("asked"); time.sleep(3)
        res["sheets: changed while it loads, the new pages print"] = \
            (p.n()["pdfs"], p.n()["asked"], p.live()) == (2, 1, 0) and "Second words" in p.words() and "Print me" not in p.words()
        screen("sheets-changed")
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets")
        # A frame that never loads: the PDF goes to a tab by itself, which the browser blocks (or not) by its own rules.
        p.js("window.__hold = 9e8"); s.key("ctrl+p", settle=0.1); time.sleep(8)
        # Looked at before anything else: a snapshot draws the page, and hid that nothing came by itself.
        n = p.n(); time.sleep(1); screen("sheets-never")
        print("  sheets, a frame that never loads:", n, "button", p.button(), flush=True)
        res["sheets: a frame that never loads is answered by itself"] = n["tabs"] + n["blocked"] == 1 and (n["tabs"] == 1 or bool(p.button()))
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets"); p.blocked(p.menu_print, "sheets")
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets")
        s.pg.goto(os.environ["SBK_BASE"].rstrip("/") + "/?file=notthere648&test"); time.sleep(6)
        for how, press in (("ctrl+p", lambda: s.key("ctrl+p", settle=1.5)), ("File > Print", p.menu_print)):
            unsaid = message_closed(s)
            press(); time.sleep(1.5)
            screen("sheets-notopen-" + how[:4])
            print("  sheets, not open:", how, p.n(), "none before", unsaid, "said", not_open_said(s), flush=True)
            res[f"sheets: a file that isn't open is not printed ({how})"] = p.n()["pdfs"] == 0 and unsaid and not_open_said(s)
        not_downloaded(s, "that can't be opened")
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets"); never_comes(s, "/?file=notthere648&test")
        s.key("ctrl+p", settle=1.5); screen("sheets-loading")
        said = json.dumps(s.snapshot())
        print("  sheets, still loading:", p.n(), "isn't open" in said, flush=True)
        res["sheets: a file still loading is not printed"] = p.n()["pdfs"] == 0 and "isn't open" in said
        # Its message stays until Close; the next press is counted in it.
        before = s.snapshot("arrived.foot") or ""
        s.click_text("toolbar:print", settle=1.5); screen("sheets-loading-toolbar")
        after = s.snapshot("arrived.foot") or ""
        print("  sheets, still loading, toolbar:", p.n(), repr(before), repr(after), flush=True)
        res["sheets: a file still loading is not printed (toolbar)"] = p.n()["pdfs"] == 0 and "times" not in before and after.startswith("2 times")
        s.key("Escape", settle=0.8)
        not_downloaded(s, "still loading")


def typing_while_it_waits():
    """The font of A1 is on its way when Print is pressed in the toolbar: typing goes on, and nothing of it is lost."""
    late = []
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        s.ctx.route("**/webfonts/georgia/*.ttf", lambda r: r.continue_() if "menu" in r.request.url else late.append(r))
        p = Page(s, "sheets")
        with s.setup(): s.hook("home.fontName", range="A1", name="Georgia"); s.hook("selection.set", range="B3")
        def keys(text): subprocess.run(["xdotool", "type", "--delay", "60", text]); s.pg.wait_for_timeout(500)
        def active(): now = s.snapshot(); return now["active"], (now["cell"] or {}).get("input"), (now["typing"] or {}).get("text")
        p.js("window.__quiet = true"); keys("half"); control = active(); s.click_text("toolbar:print", settle=1.0)
        pressed, waits = active(), p.n()["pdfs"] == 0 and bool(late)
        s.key("ArrowDown", settle=0.3); keys("first"); before = active()
        for r in late: r.continue_()
        res["sheets: a print that waited for a font prints"] = p.wait("asked")
        s.pg.wait_for_timeout(1000); after = active(); screen("sheets-waited")
        keys("last"); s.key("Enter", settle=0.8)
        cells = json.dumps([s.hook("cell.get", cell=c) for c in ("B3", "B4")])
        print("  sheets, waited:", waits, control, pressed, before, after, p.n(), cells, flush=True)
        res["sheets: the press enters the cell, then it waits"] = waits and control[2] == "half" and pressed == ("B3", "half", None)
        res["sheets: it prints what was entered"] = "half" in p.words() and "first" not in p.words()
        res["sheets: the cell opened meanwhile stays open"] = before == after == ("B4", "", "first")
        res["sheets: nothing typed is lost"] = '"half"' in cells and '"firstlast"' in cells


def not_open_said(s): return "isn't open" in (s.snapshot("arrived.text") or "")


def message_closed(s):
    """Closes the message of the press before: it stays until its Close, and would answer for the next press too."""
    if "arrived:close" in (s.snapshot().get("targets") or {}): s.click_text("arrived:close", settle=0.6)
    return not s.snapshot("arrived")


def never_comes(s, address):
    """Opens a file whose bytes never arrive: the page goes on loading."""
    s.ctx.route("**/api/files/notthere648*", lambda route: None)
    s.pg.goto(os.environ["SBK_BASE"].rstrip("/") + address); time.sleep(6)


def not_downloaded(s, when):
    got = []
    s.pg.on("download", lambda d: got.append(d.suggested_filename))
    for row in ("Microsoft Excel (.xlsx)", "PDF (.pdf)", "Web page (.html)", "Comma-separated values (.csv)"):
        unsaid = message_closed(s)
        s.click_text("menu:File", settle=0.6); s.click_text("Download", settle=0.6); s.click_text(row, settle=1.5)
        said = not_open_said(s)
        print("  sheets, download of a file", when, row, got, "none before", unsaid, "said", said, flush=True)
        res[f"sheets: a file {when} is not downloaded ({row})"] = not got and unsaid and said
        s.key("Escape", settle=0.8)


def docs():
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "docs")
        p.docs_print(twice=True)
        res["docs: Print asks the browser to print"] = p.wait("asked")
        time.sleep(5); screen("docs-print")
        res["docs: two quick presses are one print"] = (p.n()["pdfs"], p.n()["asked"], p.n()["tabs"]) == (1, 1, 0)
        res["docs: the PDF is given back"] = p.live() == 0
        s.key("Escape", settle=1.5); s.key("Escape", settle=1.5)
        subprocess.run(["xdotool", "type", "--delay", "60", "qz"]); time.sleep(1.5)
        res["docs: the keyboard is the document's again"] = "qz" in (s.snapshot("text") or "")
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "docs"); p.blocked(p.docs_print, "docs")


def slides():
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "slides")
        p.menu_print()
        res["slides: File > Print opens the PDF"] = p.wait("tabs")
        time.sleep(5)
        res["slides: the tab keeps its PDF, and only that"] = p.live() == 1 and s.pg.evaluate(FIND, "%PDF")
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "slides"); p.blocked(p.menu_print, "slides")


def main():
    for part in (sheets, typing_while_it_waits, docs, slides):
        if len(sys.argv) < 2 or part.__name__ in sys.argv[1:]: part()
    for k, v in res.items(): print(f"  {'ok  ' if v else 'FAIL'} {k}", flush=True)
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{BR}] {sum(map(bool, res.values()))} of {len(res)}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
