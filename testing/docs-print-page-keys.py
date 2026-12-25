#!/usr/bin/env python3
"""Card 540, real input: Print opened from the File menu, where a click has taken the keyboard from the page. The
document's keys do nothing behind it, and work again after Back (which shows that this reading sees a change).
Kit form, one browser per run (SBK_BASE / SBK_BROWSER). "Save these pages as PDF" is clicked by place: the Print page has no named targets."""
import os, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

BACK, SAVE_PDF = (60, 36), (200, 236)


def main():
    base, br = os.environ.get("SBK_BASE"), os.environ.get("SBK_BROWSER", "chromium")
    res = {}
    with Session(br, base=base, outdir="shots", theme="light") as s:
        s.sign_in(); s.open("docs"); time.sleep(3)
        s.hook("text.insert", text="Keep me"); time.sleep(1)
        text = lambda: s.snapshot("text") or ""  # noqa: E731
        page = lambda: s.snapshot("shell.filePage")  # noqa: E731
        before = text()
        s.click_text("menu:File"); time.sleep(0.6); s.click_text("Print")
        res["the menu opens Print"] = "Keep me" in before and bool(s.wait_for(lambda: page() == "print", secs=8))
        s.shot(f"{br}-print-from-menu")
        for k in ("ctrl+Enter", "ctrl+z"):
            s.key(k, settle=1.2)
            res[f"{k} behind Print changes nothing"] = text() == before and page() == "print"
        # On plain http, as people open Starbase at home, the browser has no save window of its own: a normal download.
        s.pg.evaluate("() => { window.showSaveFilePicker = undefined; }")
        try:
            with s.pg.expect_download(timeout=15000) as d:
                s.click_xy(*SAVE_PDF, name="Save these pages as PDF")
            with open(d.value.path(), "rb") as f:
                head = f.read(4)
            print(f"  saved: {d.value.suggested_filename!r} {head!r}", flush=True)
            res["Save these pages as PDF saves a PDF"] = head == b"%PDF"
        except Exception as e:  # noqa: BLE001
            print(f"  no download: {type(e).__name__}", flush=True); res["Save these pages as PDF saves a PDF"] = False
            s.shot(f"{br}-no-download")
        s.click_xy(*BACK, name="Back")
        res["Back closes Print"] = bool(s.wait_for(lambda: page() is None, secs=8))
        res["the text is unchanged"] = text() == before
        s.key("ctrl+z", settle=1.2)
        res["ctrl+z works again on the page"] = text() != before
    ok = bool(res) and all(res.values())
    print(f"{'PASS' if ok else 'FAIL'} [{br}] {res}", flush=True)
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
