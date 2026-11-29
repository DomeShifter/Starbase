#!/usr/bin/env python3
"""Real-input check of #20: copy text from one Starbase Doc (A) into another (B), Chromium AND Firefox.

Plain http, as production: the page must be opened by the test server's LAN address, not the localhost forward
(localhost is a secure context and would hide the bug). Give that address with --base http://<host>:<port>/
(the `ready:` line of `TESTN=<n> starsheets-testserver.sh up`).

Steps, each in tab A then tab B (two documents, two tabs of one browser):
1. Ctrl+C: A types "alpha", Shift+Home, Ctrl+C. Snapshot lastCopy.ok is true, the X clipboard (xclip) holds "alpha".
   B: click the page, Ctrl+V. B's text is exactly "alpha" (once: the old double-paste bug would give "alphaalpha").
2. Right-click Copy: A selects "alpha" again, right-click on it, click target "context: Copy". Clipboard = "alpha".
   B: End, right-click, "context: Paste": B has no own copy, so the "Press Ctrl+V now" card shows (plain http
   cannot read the clipboard); Ctrl+V. B = "alphaalpha" (one more, not two).
3. Ctrl+X: A types " beta" , Shift+Home, Ctrl+X. A's text is empty, clipboard = "alpha beta".
   B: End, Ctrl+V. B ends with "alpha beta" exactly once. A stays empty (the cut did not come back).

Usage:  python3 -I testing/docs-paste-input.py --base http://<host>:<port>/ [--browsers chromium,firefox]
"""

import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def text(s):
    return (s.snapshot("text") or "").strip()


def clip():
    return subprocess.run(["xclip", "-o", "-selection", "clipboard"], capture_output=True, text=True).stdout


def use(s, pg):
    s.pg = pg
    pg.bring_to_front()
    time.sleep(1.0)
    s.click_xy(640, 420)


def new_doc(s, br):
    s.open("docs")
    time.sleep(3)
    if br == "chromium":  # Playwright fakes page focus; let real X focus count
        s.ctx.new_cdp_session(s.pg).send("Emulation.setFocusEmulationEnabled", {"enabled": False})
    return s.pg


def menu(s, label):
    """Right-click at the caret line, then click the right-click menu entry `context: <label>` (rect from the hook)."""
    s.right_click_xy(640, 420)
    time.sleep(0.8)
    s.click_text(f"context: {label}")
    time.sleep(1.0)


def run(br, base, out):
    with Session(br, base=base, outdir=out) as s:
        s.base = base.rstrip("/")  # plain http by address, not the localhost forward
        s.sign_in("ada")
        a = new_doc(s, br)
        s.pg = s.ctx.new_page()
        b = new_doc(s, br)

        use(s, a)
        subprocess.run(["xdotool", "type", "--delay", "60", "alpha"], check=True)
        s.key("shift+Home")
        s.key("ctrl+c")
        lc = s.snapshot("lastCopy") or {}
        assert lc.get("ok") and lc.get("chars") == 5, f"lastCopy = {lc}"
        assert clip() == "alpha", f"clipboard = {clip()!r}"
        use(s, b)
        s.key("ctrl+v")
        assert text(s) == "alpha", f"B = {text(s)!r} (want 'alpha' once)"
        print(f"PASS [{br}] Ctrl+C in A, Ctrl+V in B: 'alpha' once", flush=True)

        subprocess.run(["xclip", "-selection", "clipboard"], input=b"stale", check=True)
        use(s, a)
        s.key("End")
        s.key("shift+Home")
        menu(s, "Copy")
        assert clip() == "alpha", f"clipboard after right-click Copy = {clip()!r}"
        use(s, b)
        s.key("End")
        menu(s, "Paste")
        if s.wait_for(lambda: s.snapshot("pastePromptShown"), secs=5):
            s.key("ctrl+v")
            assert s.wait_for(lambda: not s.snapshot("pastePromptShown")), (
                f"prompt did not close on Ctrl+V (B text {text(s)!r}, clipboard {clip()!r}, focus {s.pg.evaluate('document.hasFocus()+" "+document.activeElement.tagName+" "+document.visibilityState')})")
        assert text(s) == "alphaalpha", f"B = {text(s)!r} (want 'alphaalpha')"
        print(f"PASS [{br}] right-click Copy in A, right-click Paste (+Ctrl+V card) in B", flush=True)

        use(s, a)
        s.key("End")
        subprocess.run(["xdotool", "type", "--delay", "60", " beta"], check=True)
        s.key("shift+Home")
        s.key("ctrl+x")
        assert text(s) == "", f"A after Ctrl+X = {text(s)!r}"
        assert clip().lower() == "alpha beta", f"clipboard after Ctrl+X = {clip()!r}"
        use(s, b)
        s.key("End")
        s.key("ctrl+v")
        assert text(s).lower() == "alphaalphaalpha beta", f"B = {text(s)!r}"
        use(s, a)
        assert text(s) == "", f"A changed after the paste in B: {text(s)!r}"
        print(f"PASS [{br}] Ctrl+X in A, Ctrl+V in B: once, A stays empty", flush=True)
    return True


def main():
    a = sys.argv[1:]
    if "--remote" not in a:
        return ship_and_run(os.path.abspath(__file__), a, "/tmp/docs_paste_input", pyname="docs_paste_input.py",
                            shots_to=os.path.join(os.getcwd(), "shots", "docs-paste-input"))
    assert "--base" in a, "give --base http://<host>:<port>/ (plain http, the test server's LAN address)"
    base = a[a.index("--base") + 1]
    brs = (a[a.index("--browsers") + 1] if "--browsers" in a else "chromium,firefox").split(",")
    bad = 0
    for br in brs:
        try:
            run(br, base, f"shots/{br}")
        except Exception as ex:  # noqa: BLE001
            bad += 1
            print(f"FAIL [{br}] {type(ex).__name__}: {str(ex)[:300]}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
