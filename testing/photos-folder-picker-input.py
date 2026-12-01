#!/usr/bin/env python3
"""Verify Photos folder browsing and root-relative input on a disposable CT105 clone."""

import argparse
import sys
from pathlib import Path
from urllib.parse import urlencode
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive")
        name = f"00 Picker {browser} {uuid4().hex[:6]}"
        folder = s.pg.request.post(s.base + "/api/folders?" + urlencode({"name": name})).json()["path"]
        child = s.pg.request.post(s.base + "/api/folders?" + urlencode({"path": folder, "name": "Nested"})).json()["path"]
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        state = lambda: (s.snapshot("account.folders") or {})  # noqa: E731
        s.click_text("account:avatar", button=3)
        s.click_text("tab:Folders")
        assert s.wait_for(lambda: "settings:folders:photos" in tg(), secs=8), "Folders tab missing"
        for row in [r["path"] for r in state().get("photos", [])]:  # start from an empty Photos list
            s.click_text(f"settings:folders:photos:remove:{row}")
        assert s.wait_for(lambda: not state().get("photos"), secs=8)
        s.click_text("settings:folders:photos:add")
        assert s.wait_text(f"settings:folders:photos:browse:{name}"), "picker shows no new folder"
        s.click_text(f"settings:folders:photos:browse:{name}")
        assert s.wait_text("settings:folders:photos:browse:Nested")
        s.click_text("settings:folders:photos:browse:Nested")
        assert s.wait_for(lambda: "settings:folders:photos:browse:Nested" not in tg())
        s.click_text("settings:folders:photos:up")
        assert s.wait_text("settings:folders:photos:browse:Nested")
        s.click_text("settings:folders:photos:browse:Nested")
        assert s.wait_for(lambda: "settings:folders:photos:browse:Nested" not in tg())
        s.click_text("settings:folders:photos:use")
        assert s.wait_for(lambda: any(r["path"] == child for r in state().get("photos", [])), secs=15), state()
        s.key("Escape")
        s.click_text("drive:photo_mode")
        assert s.wait_for(lambda: s.snapshot("home.photos.folder") == child, secs=15)
        print(f"PASS {browser}: leading slash saves, nested browse goes up and down, and Photos opens the chosen folder", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/codex54-picker-input", env="set -o pipefail &&"))
    for browser in ("chromium", "firefox"):
        check(browser, args.testn)
