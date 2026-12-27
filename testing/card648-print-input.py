#!/usr/bin/env python3
"""Card 648, real input: every press of Print has an answer, in Sheets, Docs and Slides.
Kit form, one browser per run (SBK_BASE / SBK_BROWSER). The browser's popup blocker is on (Playwright turns it off).
What counts as an answer: the browser was asked to print the PDF frame, a tab opened, or the message with Open. The
print window itself is the browser's own and in no page picture, so the pictures here are of the whole screen."""
import json, os, subprocess, sys, time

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

# Counts what the page asks of the browser. __refuse: the browser won't print a frame; __block: it opens no tab.
# "A minute later" is 3 seconds here.
SPY = """(() => { if (window !== top || window.__n) return;
 const n = window.__n = { pdfs: 0, asked: 0, tabs: 0, blocked: 0 }, live = window.__live = new Set();
 const st = window.setTimeout; window.setTimeout = (f, ms, ...r) => st.call(window, f, ms === 60000 ? 3000 : ms, ...r);
 const wo = window.open; window.open = (...a) => { const w = window.__block ? null : wo.apply(window, a); n[w ? 'tabs' : 'blocked']++; return w; };
 const d = Object.getOwnPropertyDescriptor(HTMLIFrameElement.prototype, 'contentWindow');
 Object.defineProperty(HTMLIFrameElement.prototype, 'contentWindow', { configurable: true, get() { const w = d.get.call(this);
   if (!w || !this.src.startsWith('blob:')) return w;
   return new Proxy({}, { get(_, k) { if (k === 'print') return () => { if (window.__refuse) throw new Error('refused'); w.print(); n.asked++; };
     const v = w[k]; return typeof v === 'function' ? v.bind(w) : v; } }); } });
 const co = URL.createObjectURL, ro = URL.revokeObjectURL;
 URL.createObjectURL = b => { const u = co.call(URL, b); if (b.type === 'application/pdf') { live.add(u); n.pdfs++; } return u; };
 URL.revokeObjectURL = u => { live.delete(u); return ro.call(URL, u); };
})()"""
FIND = "async w => { for (const u of window.__live) if ((await (await fetch(u)).text()).includes(w)) return true; return false }"
res = {}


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
        res[f"{what}: nothing is left after the tab"] = (self.live(), self.frames()) == (0, 0)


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
            subprocess.run(["xdotool", "type", "--delay", "60", "half"]); time.sleep(0.5)
            before = p.n()["asked"]
            s.key("ctrl+p", settle=0.1)
            res["sheets: ctrl+p in an open cell prints"] = bool(s.wait_for(lambda: p.n()["asked"] > before, secs=8, every=0.25))
            # Also says that the keyboard was the page's again after the print window.
            res["sheets: with what was typed"] = p.s.pg.evaluate(FIND, "half")
            time.sleep(1.5); screen("sheets-half")
            res["sheets: one frame at most"] = p.frames() <= 1
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "sheets"); p.blocked(p.menu_print, "sheets")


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
        res["slides: the PDF is given back"] = p.live() == 0
    with Session(BR, base=os.environ["SBK_BASE"], outdir="shots", theme="light") as s:
        p = Page(s, "slides"); p.blocked(p.menu_print, "slides")


def main():
    for part in (sheets, docs, slides):
        if len(sys.argv) < 2 or part.__name__ in sys.argv[1:]: part()
    for k, v in res.items(): print(f"  {'ok  ' if v else 'FAIL'} {k}", flush=True)
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{BR}] {sum(map(bool, res.values()))} of {len(res)}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
