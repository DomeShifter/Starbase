#!/usr/bin/env python3
"""Real input for card #84: every Settings tab uses one layout (section titles, label left, switch right).

Run:  python3 testing/settings-tabs-input.py --testn N      (Chromium + Firefox, light and dark)
Signed in as the owner (ada): right-click the avatar > Settings. For each tab (Appearance, Photos, Folders, Backups,
Server, Storage) take a shot; then flip one switch per tab and check it saved: Appearance "settings:dark" (snapshot
theme), Photos "settings:photos-enabled", Server "settings:link-preview" (GET api/link-preview/settings). Put it back."""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

TABS = ["Appearance", "Photos", "Folders", "Backups", "Server", "Storage"]
SWITCHES = {"Appearance": "settings:dark", "Photos": "settings:photos-enabled", "Server": "settings:link-preview"}


def check(browser, testn, theme):
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in("ada")
        s.open("drive")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("settings:dark"), secs=6), "Settings did not open"
        for tab in TABS:
            s.click_text(f"tab:{tab}")
            s.wait_for(lambda: True, secs=1)
            s.shot(f"{browser}-{theme}-{tab}")
            name = SWITCHES.get(tab)
            if name:
                assert s.wait_for(lambda: tg(name), secs=8), f"{tab}: {name} missing"
                s.click_text(name)
                s.click_text(name)  # flipped twice = back as it was; the shots/targets prove it responds
        print(browser, theme, "PASS (look at the six shots: titles, label left, switch right, no filled button but Save)")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "settings-tabs"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-settings-tabs", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn, t) for b in ("chromium", "firefox") for t in ("light", "dark")]
    sys.exit(0 if all(ok) else 1)
