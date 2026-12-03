"""Shared start for the Notes real-input scripts (card 125). Runs ON CT105 under the browser kit:
  ~/.claude/tools/starbase-browser-kit run <job> notes-<x>-input.py [--browser chromium|firefox]
(starbase_ui.py from ~/.claude/tools must sit next to the script: the kit ships siblings.)
A brand-new account per call (kit session(fresh_user=True)), so no notebooks from earlier runs pile up."""
import os
from starbase_browser import session as kit_session
from starbase_ui import Session


def new_account(browser):
    with kit_session(browser=browser, fresh_user=True, verify_theme=False) as k:
        return k.user, k.password


def open_session(browser):
    """A starbase_ui Session (real xdotool input, theme verified on open) signed in as a fresh account."""
    user, password = new_account(browser)
    s = Session(browser, base=os.environ["SBK_BASE"], outdir=os.environ.get("SBK_SHOTS", "shots"),
                theme="light" if os.environ.get("SBK_LIGHT") else "dark")
    s.sign_in(user, password)
    return s
