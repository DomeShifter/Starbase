#!/usr/bin/env python3
"""Real input for card #84: every Settings tab uses one layout (section titles, label left, switch right).

Run:  python3 testing/settings-tabs-input.py --testn N      (Chromium + Firefox, light and dark)
Signed in as the owner (ada): right-click the avatar > Settings. For each tab (Appearance, Photos, Folders, Backups,
the one Folders tab) take a shot; then flip one switch per tab and check it saved: Appearance "appearance:now" (snapshot
theme), Photos "settings:photos-enabled", Folders "settings:link-preview" (in Joining and links) (GET api/link-preview/settings). Put it back."""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

TABS = ["Appearance", "Photos", "Folders", "Backups"]
SWITCHES = {"Appearance": "appearance:now", "Photos": "settings:photos-enabled", "Folders": "settings:link-preview"}


READ = {
    "Appearance": "localStorage.getItem('starbase_drive_dark')",
    "Photos": "localStorage.getItem('starbase_photos_available')",
    "Folders": "fetch('api/link-preview/settings').then(r => r.text())",
}


def check(browser, testn, theme):
    with Session(browser, testn=testn, theme=theme) as s:
        s.sign_in("ada")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        read = lambda tab: s.pg.evaluate(READ[tab])  # noqa: E731

        def open_tab(tab):
            s.open("drive")
            s.click_text("account:avatar", button=3)
            assert s.wait_for(lambda: tg("appearance:now"), secs=8), "Settings did not open"
            s.click_text(f"tab:{tab}")

        for tab in TABS:
            open_tab(tab)
            s.wait_for(lambda: True, secs=1)
            s.shot(f"{browser}-{theme}-{tab}")
            name = SWITCHES.get(tab)
            if not name:
                continue
            assert s.wait_for(lambda: tg(name), secs=8), f"{tab}: {name} missing"
            before = read(tab)
            s.click_text(name)
            s.wait_for(lambda: read(tab) != before, secs=8)
            after = read(tab)
            assert after != before, f"{tab}: switch did not save ({before!r})"
            open_tab(tab)  # reload: still flipped
            assert read(tab) == after, f"{tab}: not kept after reload"
            assert s.wait_for(lambda: tg(name), secs=8), f"{tab}: {name} missing after reload"
            s.wait_for(lambda: False, secs=1.5)
            s.click_text(name)  # flip back
            s.wait_for(lambda: read(tab) != after, secs=8)
            assert read(tab) != after, f"{tab}: could not flip back ({before!r} -> {after!r} -> {read(tab)!r})"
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
