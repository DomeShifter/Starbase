#!/usr/bin/env python3
"""Card 540, real input: Docs' File > Print is a page of its own, and nothing opens another of the engine's File pages.
Kit form, one browser and one theme per run (SBK_BASE / SBK_BROWSER / SBK_LIGHT). It reads which page is
open from the test state (`shell.filePage`), which came with the card: an older build answers nothing, so its run says nothing.
The Print page is the engine's canvas and has no named targets, so its few fixed controls are clicked by place."""
import os, re, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import playwright.sync_api as P  # noqa: E402
from starbase_ui import Session  # noqa: E402

# Playwright's Firefox has the PDF viewer off, unlike Firefox itself. Print then opens a tab (that way is
# card648-print-input.py's); with the viewer on, a PDF that is saved opens in a tab as well and no download is told.
VIEWER = [True]
launch = P.BrowserType.launch
def as_people_have_it(self, **k):  # noqa: E302
    if self.name == "firefox" and VIEWER[0]: k["firefox_user_prefs"] = {"pdfjs.disabled": False}
    return launch(self, **k)
P.BrowserType.launch = as_people_have_it  # noqa: E305

BACK, PRINT, SAVE_PDF = (60, 36), (200, 150), (200, 236)


def main():
    base = os.environ.get("SBK_BASE")
    br = os.environ.get("SBK_BROWSER", "chromium")
    theme = "light" if os.environ.get("SBK_LIGHT") else "dark"
    testn = int(sys.argv[sys.argv.index("--testn") + 1]) if "--testn" in sys.argv and not base else None
    res, tag = {}, f"{br}-{theme}"
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        s.hook("text.insert", text="Print me"); s.hook("design.pageColor", color="FFE08A"); time.sleep(1)
        page = lambda: s.snapshot("shell.filePage")  # noqa: E731
        shown = lambda secs=8: s.wait_for(lambda: page() == "print", secs=secs)  # noqa: E731
        closed = lambda secs=8: s.wait_for(lambda: page() is None, secs=secs)  # noqa: E731

        s.key("ctrl+p", settle=1.5)
        res["ctrl+p opens Print"] = bool(shown())
        time.sleep(1.5); s.shot(f"{tag}-print")
        s.click_xy(*BACK, name="Back"); res["Back closes Print"] = bool(closed())
        s.key("ctrl+p", settle=1.5); shown()
        s.key("Escape", settle=1.0); res["Esc closes Print"] = bool(closed())
        s.pg.keyboard.type("Z"); time.sleep(1)
        res["typing goes on in the document"] = "Z" in (s.snapshot("text") or "")

        for p in ("home", "open", "info", "recover", "options"):
            s.hook("ui.backstage", value=True, page=p); time.sleep(0.8)
            res[f"{p} does not open"] = page() is None
            if page() is not None: s.shot(f"{tag}-{p}"); s.hook("ui.backstage", value=False); time.sleep(0.5)

        s.key("ctrl+p", settle=1.5); res["Print opens again after all that"] = bool(shown())
        s.click_xy(*PRINT, name="Print", settle=2.0)
        s.wait_for(lambda: s.pg.evaluate("[...document.querySelectorAll('iframe')].some(f => f.src.startsWith('blob:'))"), secs=15)
        head = s.pg.evaluate("""async () => { const f = [...document.querySelectorAll('iframe')].find(f => f.src.startsWith('blob:'));
            if (!f) return ''; const b = new Uint8Array(await (await fetch(f.src)).arrayBuffer());
            return String.fromCharCode(...b.slice(0, 4)) + ' ' + b.length }""")
        print(f"  frame: {head!r}, frames: " + str(s.pg.evaluate("[...document.querySelectorAll('iframe')].map(f => f.id + ' ' + f.src.slice(0, 40))")), flush=True)
        res["Print hands the browser a PDF"] = head.startswith("%PDF")
        print(f"  after printing and before any other key: {page()!r}", flush=True)
        s.key("Escape", settle=1.0); print(f"  after one Esc: {page()!r}", flush=True)
    # A window of their own: after a print the browser's print window may have the keyboard, and Alt+F2 (the engine's
    # Save as) leaves Ctrl+P dead in this browser set-up, before the card too.
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        s.key("ctrl+p", settle=1.5)
        res["the keyboard reaches Docs"] = bool(s.wait_for(lambda: s.snapshot("shell.filePage") == "print", secs=8))
        s.key("Escape", settle=1.0)
        for k in ("alt+f", "alt+F2"):
            s.key(k, settle=1.2); now = s.snapshot("shell.filePage"); res[f"{k} opens no File page"] = now is None
            print(f"  {k}: {now!r}", flush=True); s.key("Escape", settle=0.6)
    VIEWER[0] = False
    # Card 648: "Save these pages as PDF" has the text from before the open suggestions.
    with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        s.pg.evaluate("() => { window.showSaveFilePicker = undefined; }")

        def saved():
            s.key("ctrl+p", settle=1.5); s.wait_for(lambda: s.snapshot("shell.filePage") == "print", secs=8)
            with s.pg.expect_download(timeout=15000) as d: s.click_xy(*SAVE_PDF, name="Save these pages as PDF")
            b = open(d.value.path(), "rb").read()
            s.key("Escape", settle=1.0); s.wait_for(lambda: s.snapshot("shell.filePage") is None, secs=8)
            return re.sub(rb"/(CreationDate|ModDate) ?\([^)]*\)|/ID ?\[[^\]]*\]|<xmp:\w+Date>[^<]*|<xmpMM:\w+>[^<]*", b"", b)

        s.pg.keyboard.type("The agreed words"); time.sleep(1); before = saved()
        s.hook("review.trackChanges", value=True); time.sleep(0.5)
        s.pg.keyboard.type(" and suggested ones"); time.sleep(1)
        res["the suggestion is in the document"] = "suggested ones" in (s.snapshot("text") or "")
        res["the PDF leaves the suggestion out"] = saved() == before
        res["and the document keeps it"] = "suggested ones" in (s.snapshot("text") or "")
        s.hook("review.acceptAll"); time.sleep(1)
        res["accepted, it is in the PDF"] = saved() != before
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{tag}] {res}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
