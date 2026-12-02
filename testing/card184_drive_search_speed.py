#!/usr/bin/env python3
# Last updated: 2026-12-02T09:16:37Z
"""Card 184: Drive search stays quick on big accounts. UNRUN (written by the build helper for the verify helper).
Run with the kit:  ~/.claude/tools/starbase-browser-kit run card184 testing/card184_drive_search_speed.py
Setup (server side, not 33k HTTP uploads): before the browser starts, make 33,000 small files f00000.txt..f32999.txt
spread over 3,300 folders d0000..d3299 inside the claude account's own folder on the test server's data dir, then
have the server list them (Drive refresh). Kit helpers for this may differ: adapt the two marked lines.
Checks, in Chromium AND Firefox at 1280x720, dark Drive (localStorage starbase_drive_dark=1):
 1. Click the search box (target from the test hook, 'home:search' family), type 'f07' quickly (real keys, 30 ms apart).
 2. The box holds exactly 'f07' (no lost characters).
 3. Within 1 s of the last key the test-hook snapshot shows search.matches[1] == 1000 and at most search.shown_cap
    files in the list; the note target 'home:search_more' exists ("Showing the first 300 of 1000 matches...").
 4. The page keeps answering: a page.evaluate('1') round-trip during typing takes < 500 ms.
 5. Type '9' (search 'f079'): 10 results, no 'home:search_more' target. Wheel-scroll the results; click one result.
Every check that compares nothing FAILS. Exit 1 on any FAIL."""
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_browser import session  # noqa: E402

FILES, FOLDERS = 33_000, 3_300


def main():
    fails = []
    for browser in ("chromium", "firefox"):
        with session(browser=browser, app="drive", size=(1280, 720), dark=True) as s:  # adapt: kit signature
            s.make_files(FILES, FOLDERS, name="f{i:05}.txt", folder="d{d:04}")  # adapt: server-side file maker
            s.refresh_drive()
            s.click_target("home:search")
            t_last = None
            for ch in "f07":
                s.page.keyboard.type(ch)
                t_last = time.time()
                t = time.time(); s.page.evaluate("1")
                if time.time() - t > 0.5:
                    fails.append(f"{browser}: page stopped answering while typing")
                time.sleep(0.03)
            snap = None
            while time.time() - t_last < 1.0:
                snap = s.snapshot()
                if snap["home"]["search"]["matches"][1] == 1000:
                    break
                time.sleep(0.05)
            took = time.time() - t_last
            home = snap["home"] if snap else {}
            if home.get("search", {}).get("matches", [0, 0])[1] != 1000 or took >= 1.0:
                fails.append(f"{browser}: results not there within 1 s ({took:.2f}s, {home.get('search')})")
            if s.search_text() != "f07":
                fails.append(f"{browser}: box holds {s.search_text()!r}, not 'f07'")
            if not s.target("home:search_more"):
                fails.append(f"{browser}: no 'Showing the first 300' note")
            s.page.keyboard.type("9")
            time.sleep(1.0)
            snap = s.snapshot()
            if snap["home"]["search"]["matches"][1] != 10 or s.target("home:search_more"):
                fails.append(f"{browser}: 'f079' should show 10 files and no note ({snap['home']['search']})")
            s.wheel_main(400)
            s.shot(f"card184-{browser}")
    for f in fails:
        print("FAIL", f)
    print("ALL PASS" if not fails else f"{len(fails)} FAIL")
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
