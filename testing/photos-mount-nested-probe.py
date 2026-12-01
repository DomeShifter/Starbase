#!/usr/bin/env python3
"""Probe #146: ada has a nested Photos folder inside an assigned mount ('Images/Avatars & Profile Pics').
Opens Photos and dumps what the app holds. python3 testing/photos-mount-nested-probe.py --testn N"""
import argparse, json, os, sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in("ada")
        s.open("drive", tab="photos"); time.sleep(8)
        h = s.snapshot("home.photos") or {}
        txt = json.dumps(h)
        print(browser, "keys", sorted(h)[:40])
        print(browser, "count", h.get("count"), "scope", h.get("scope"), "avatars-in-snapshot", txt.count("Avatars"))
        print(browser, "photos-snapshot", txt[:1500])
        # Photos > Photos lists the picked folder; clicking it narrows, "All photos" goes back.
        s.click_text("Photos"); time.sleep(3)
        row = "photos:folder:ada/starbase-mounts/Media/Images/Avatars & Profile Pics"
        s.click_text(row); time.sleep(6)
        narrowed = s.snapshot("home.photos") or {}
        print(browser, "after folder click: count", narrowed.get("count"), "scope", narrowed.get("scope"))
        s.click_text("photos:library:all"); time.sleep(6)
        back = s.snapshot("home.photos") or {}
        print(browser, "after All photos: count", back.get("count"), "scope", back.get("scope"))
        return (h.get("count") or 0) > 4 and (narrowed.get("count") or 0) > 0 and (back.get("count") or 0) > (narrowed.get("count") or 0)


if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("--testn", type=int, required=True); p.add_argument("--remote", action="store_true")
    p.add_argument("--browser", default="chromium")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-nested-probe", env="set -o pipefail &&"))
    ok = check(a.browser, a.testn)
    print("PASS" if ok else "FAIL"); sys.exit(0 if ok else 1)
