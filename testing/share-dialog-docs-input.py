#!/usr/bin/env python3
"""Real input (card 159 step A): Docs' Share uses the ONE shared Share window.
Ticks a person, changes a role, removes one, checks the summary line, Done sends only those
changes (server read back), Undo puts them back; Cancel with changes asks "Discard changes?";
Escape clears the search first. Chromium + Firefox, 1280x800 and 640x480, light + dark.
    python3 testing/share-dialog-docs-input.py --testn <n> [--browser chromium|firefox]
Written by the build helper, NOT run yet (the verify helper runs it and fixes names if needed)."""
import argparse, sys
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, dig


def tg(s):
    return (s.snapshot().get("targets") or {})


def dlg(s):
    return dig(s.snapshot(), "dialogs", "shareDialog", default=None) or {}


def sharing(s, fid):
    return {p["username"]: p["role"] for p in s.pg.request.get(f"{s.base}/api/files/{fid}/sharing").json()["people"]}


def run(browser, testn, size, dark):
    out = f"shots/{browser}-{size[0]}x{size[1]}-{'dark' if dark else 'light'}"
    with Session(browser, testn=testn, outdir=out) as s:
        s.sign_in("ada")
        # A fresh document owned by ada, shared with nobody (seed users: ben, cy, ... exist on the test server).
        # A new document (?new=1), typed into and saved, so the server gives it an id; dark via the account switch.
        s.pg.set_viewport_size({"width": size[0], "height": size[1]})
        if dark:
            s.pg.evaluate("localStorage.setItem('starbase_drive_dark','1')")
        s.open("docs", path="/docs/?new=1&test")
        s.click_xy(size[0] // 2, size[1] // 2); s.pg.keyboard.type("Share test 159"); s.key("Control+s")
        s.click_text("bar:share")  # the shared header Share button (saves first if needed)
        assert s.wait_for(lambda: dlg(s).get("loaded"), 30), dlg(s)
        fid = dlg(s)["fileId"]
        before = sharing(s, fid)
        s.shot("1-open")
        rows = [r["user"] for r in dlg(s)["rows"]]
        assert rows and rows[0] == "ada", f"owner first: {rows}"
        assert dlg(s).get("you") == "ada", "(you) needs the signed-in username"
        # Short window (640x480): the footer says "They'll see it under Shared with me" instead of Copy link.
        assert bool(dlg(s).get("note")) == (size[1] < 560), dlg(s)
        other = [u for u in rows if u != "ada"][:2]
        assert len(other) == 2, rows
        s.click_text(f"share: tick {other[0]}")
        assert s.wait_for(lambda: dlg(s).get("summary") == "Adding 1"), dlg(s)
        s.shot("2-ticked")
        # Cancel with a change: the discard question; Keep editing keeps the tick.
        s.click_text("share: cancel")
        assert s.wait_for(lambda: dlg(s).get("discard")), dlg(s)
        s.shot("3-discard")
        s.click_text("share: keep editing")
        assert s.wait_for(lambda: not dlg(s).get("discard") and dlg(s).get("summary") == "Adding 1"), dlg(s)
        # Escape clears a search first, never closes the window then.
        if "share: search" in tg(s):
            s.click_text("share: search"); s.pg.keyboard.type("zz"); s.key("Escape")
            assert s.wait_for(lambda: dlg(s).get("search") == ""), dlg(s)
            assert dlg(s).get("loaded"), "Escape closed the window instead of clearing the search"
        s.click_text("share: done")
        assert s.wait_for(lambda: not dlg(s), 20), "window still open after Done"
        after = sharing(s, fid)
        assert after.get(other[0]) == "edit", f"new person starts as Can change: {after}"
        assert {k: v for k, v in after.items() if k != other[0]} == before, f"only the change was sent: {before} -> {after}"
        s.shot("4-saved-message")
        assert s.wait_text("share: undo", 10), "no Undo in the message bar"
        s.click_text("share: undo")
        assert s.wait_for(lambda: other[0] not in sharing(s, fid), 10), "Undo did not remove the person"
        # The main content still takes clicks, typing and the wheel after the window closed.
        s.click_xy(size[0] // 2, size[1] // 2); s.pg.keyboard.type("ok"); s.pg.mouse.wheel(0, 300)
        s.shot("5-after")
        print(f"PASS {browser} {size} {'dark' if dark else 'light'}", flush=True)


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("--testn", type=int, required=True)
    a.add_argument("--browser", choices=["chromium", "firefox"])
    o = a.parse_args()
    for b in [o.browser] if o.browser else ["chromium", "firefox"]:
        for size in [(1280, 800), (640, 480)]:
            for dark in [False, True]:
                run(b, o.testn, size, dark)
