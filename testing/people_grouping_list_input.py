#!/usr/bin/env python3
"""Card 182 PR 7 (grouping quality), real input for the verify helper. Run with the browser kit:
  starbase-browser-kit run c182p7 testing/people_grouping_list_input.py
Seeds the NASA Commons set (16 portraits, 4 people; --pics DIR of <person><n>.jpg), opens
Photos > People in Chromium and Firefox, waits for face finding to finish, and records the People
list from the test hook: number of entries, one-face entries, and "Same person?" cards. One
screenshot per browser. This PR changes no grouping by default (see the PR body for the numbers),
so the list must match main's: compare the counts with a run on main (before/after).
Smoke: clicks into the grid, types in the search box, wheel-scrolls, each asserted by the hook."""
import json, os, sys
from starbase_browser import session  # the kit: claims TESTN, logs in as claude, dark, cleans up

PICS = os.environ.get("PICS") or (sys.argv[1] if len(sys.argv) > 1 else "")


def main():
    assert PICS and os.path.isdir(PICS), "give the NASA pictures folder (PICS=dir or first argument)"
    out = {}
    for browser in ("chromium", "firefox"):
        with session(browser=browser, app="photos") as s:
            s.upload_dir(PICS, as_is=True)
            s.goto("photos#people")
            snap = s.wait_hook(lambda h: h.get("people", {}).get("loaded") and not h.get("people", {}).get("busy"), timeout=600)
            ppl = snap["people"]
            out[browser] = {"entries": len(ppl.get("entries", [])), "one_face": sum(1 for e in ppl.get("entries", []) if e.get("count") == 1), "questions": len(ppl.get("questions", []))}
            s.click_target("people.grid")
            s.type_into("people.search", "ald")
            s.wheel("people.grid", 300)
            s.shot(f"people-list-{browser}")
    print(json.dumps(out, indent=1))
    assert out["chromium"] == out["firefox"], "both browsers show the same list"


if __name__ == "__main__":
    main()
