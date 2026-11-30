#!/usr/bin/env python3
"""Card #90 regression check: the browser Docs and Slides still sign in, and a wrong password is refused.

The card changes the DESKTOP "Connect to a server" dialog of Docs and Slides (one shared dialog built from
starbase_design::ui). That dialog is not in the browser, so it is covered by the kittests in
starsheets/crates/connect/src/dialog.rs. This script only proves the web apps were not disturbed.
Run on the build box inside xvfb-run, with starbase_ui.py next to it:
    python3 signin-docs-slides-input.py <chromium|firefox> <test server number>
"""
import json
import sys

from starbase_ui import Session


def main():
    args = [a for a in sys.argv[1:] if a != "--remote"]
    browser, testn = args[0], int(args[1])
    with Session(browser, testn=testn) as s:
        r = s.ctx.request.post(
            s.base + "/api/login",
            data=json.dumps({"username": "ada", "password": "definitely-wrong"}),
            headers={"content-type": "application/json"},
        )
        assert r.status in (400, 401, 403), f"wrong password gave {r.status}"
        s.sign_in("ada")
        for app in ("docs", "slides"):
            s.open(app)
            assert s.signed_in(), f"{app}: not signed in"
        print("PASS signin-docs-slides", browser)


if __name__ == "__main__":
    main()
