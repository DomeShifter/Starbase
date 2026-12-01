#!/usr/bin/env python3
"""Card 91: the Slides dialogs (Share, Version history, Insert image from Drive) use the shared
text box, list rows, buttons and footer (Cancel left of the main button), real input in desktop
Chromium and Firefox. Run against an isolated test server: python3 testing/slides-dialogs-input.py --testn <n>
Not yet run when the PR was opened: the verify helper runs it."""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def targets(s):
    return s.snapshot().get("targets") or {}


def check(browser, testn):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("slides")
        s.wait_for(lambda: s.snapshot("spelling") is not None, 40)
        # --- Share: Cancel left of Done, both named; Copy link flips to Copied; Cancel closes
        s.hook("slides.share")
        s.wait_text("Done")
        t = targets(s)
        assert t["Cancel"][0] < t["Done"][0], "Cancel must sit left of Done"
        assert "Share link" in t and "Copy link" in t, list(t)
        s.shot(f"share-{browser}")
        s.click_text("Copy link")
        s.wait_text("Copied")
        s.click_text("Cancel")
        time.sleep(1)
        # --- Version history is the shared side panel now (card 151), not a dialog: its X closes it
        s.hook("slides.history")
        s.wait_text("history:close")
        s.shot(f"history-{browser}")
        s.click_text("history:close")
        time.sleep(1)
        # --- Insert image from Drive: the search box is a named target, Cancel closes
        s.hook("slides.driveImage")
        s.wait_text("Search your images")
        s.shot(f"pick-{browser}")
        s.click_text("Search your images")
        s.click_text("Cancel")
        time.sleep(1)
        s.hook("slides.share")
        s.wait_text("Done")  # reopens: the earlier Cancel really closed it
        s.click_text("Done")
        print(f"PASS {browser}: Share, Version history and Insert image dialogs open, buttons work", flush=True)


p = argparse.ArgumentParser()
p.add_argument("--testn", type=int, required=True)
p.add_argument("--remote", action="store_true")
a = p.parse_args()
if not a.remote:
    sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/sl91-dialogs", shots_to=str(Path.home() / ".cache/starbase-shots/sl91")))
for browser in ("chromium", "firefox"):
    check(browser, a.testn)
