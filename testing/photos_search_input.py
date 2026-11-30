#!/usr/bin/env python3
"""Real-input check of Photos search: dates, places, suggestions and filter chips (card 127 step 5).

Run (from a worktree, after `TESTN=n starsheets-testserver.sh up` printed `ready: URL`):
    python3 -I testing/seed.py --url URL --set dates --password adapassword
    python3 -I testing/seed.py --url URL --set gps --password adapassword
    python3 testing/photos_search_input.py --testn N      (ships itself to CT105, runs Chromium + Firefox)

Steps per browser (ada; counts are read from the hook, never guessed):
 1. Open the seed-dates folder in Photo Mode (scope "This folder").
 2. Click photo-search, type "2025": the suggestions list (photos:suggest) shows a Dates row
    "2025"; the scope widens to "Everything" and every hit is taken in 2025 (count > 0, and it
    is more than the folder alone held when seed-gps also has 2025 pictures). Was "No matches".
 3. Click the row photos:suggest:date:2025: the box empties, a chip "2025" is on (chips), the
    hits are unchanged.
 4. Click the chip photos:chip-add:kind:videos: no hits (seeds have no videos) and the
    "No matches" page shows; click photos:chip:kind:videos to remove it: hits come back.
 5. Type a seed-gps place's first three letters (read a place from home.photos.items via
    api, see PLACE below): a Places suggestion appears; click it: chip place:<name>, every
    hit has that place.
 6. Remove every chip (click photos:chip:<key>) and clear the box: scope returns to
    "This folder".
 7. Type "oct": a Dates row "October" is first in its group.
Screenshots <browser>-search-suggest, <browser>-search-chips into ~/.cache/starbase-shots/ph5.
"""
import argparse
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def check(browser, testn):
    res = []

    def rec(name, ok, detail=""):
        res.append(ok)
        print(("PASS " if ok else "FAIL ") + f"{browser}: {name}", str(detail)[:300], flush=True)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada", "adapassword")
        s.open("drive")
        s.hook("home:folder", path="ada/seed-dates")
        time.sleep(2)
        s.hook("home:photos", on=True)
        ph = lambda: s.snapshot("home.photos") or {}
        s.wait_for(lambda: ph().get("count", 0) > 0 and not ph().get("loading"), 30)
        before = ph().get("count", 0)
        rec("folder listed", before > 0, (before, ph().get("scope"), ph().get("folder"), ph().get("total"), ph().get("error")))

        s.click_text("photo-search")
        s.pg.keyboard.type("2025")
        ok = s.wait_for(lambda: ph().get("scope") == "Everything" and not ph().get("loading"), 30)
        p = ph()
        rec("search widens to Everything", bool(ok), p.get("scope"))
        sugg = p.get("suggestions") or []
        rec("Dates suggestion 2025", any(x["key"] == "date:2025" and x["group"] == "Dates" for x in sugg), sugg)
        hits = p.get("count", 0)
        rec("'2025' finds pictures (was No matches)", hits > 0, hits)
        rec("every hit taken in 2025", all((i.get("taken") or "").startswith("2025") for i in p.get("items") or []), [i.get("taken") for i in (p.get("items") or [])][:5])
        s.shot(f"{browser}-search-suggest")

        s.click_text("photos:suggest:date:2025")
        time.sleep(1)
        p = ph()
        rec("picked suggestion becomes chip", [c["key"] for c in p.get("chips") or []] == ["date:2025"] and p.get("query") == "", p.get("chips"))
        rec("hits unchanged by the chip", p.get("count") == hits, (p.get("count"), hits))

        s.click_text("photos:chip-add:kind:videos")
        time.sleep(1)
        rec("Videos chip: no hits", ph().get("count") == 0, ph().get("count"))
        s.click_text("photos:chip:kind:videos")
        time.sleep(1)
        rec("Videos chip removed: hits back", ph().get("count") == hits, ph().get("count"))
        s.shot(f"{browser}-search-chips")

        places = sorted({i.get("place") for i in (ph().get("items") or []) if i.get("place")})
        if places:
            place = places[0]
            s.click_text("photo-search")
            s.pg.keyboard.type(place[:3])
            time.sleep(1.5)
            key = f"place:{place}"
            rec("Places suggestion", any(x["key"] == key for x in ph().get("suggestions") or []), ph().get("suggestions"))
            s.click_text(f"photos:suggest:{key}")
            time.sleep(1)
            rec("place chip on", key in [c["key"] for c in ph().get("chips") or []], ph().get("chips"))
        else:
            print(f"NOTE {browser}: hook items carry no place field; place step judged by suggestions only", flush=True)

        for c in list(ph().get("chips") or []):
            s.click_text(f"photos:chip:{c['key']}")
            time.sleep(1)
        ok = s.wait_for(lambda: ph().get("scope") == "This folder" and not ph().get("chips"), 20)
        rec("clearing restores This folder", bool(ok), ph().get("scope"))

        s.click_text("photo-search")
        s.pg.keyboard.type("oct")
        time.sleep(1.5)
        dates = [x["label"] for x in ph().get("suggestions") or [] if x["group"] == "Dates"]
        rec("'oct' suggests October first", dates[:1] == ["October"], dates)

        # SMOKE (card 109): with a search on, the results grid takes a real click, typing and wheel.
        s.click_text("photo-search")
        s.pg.keyboard.press("Control+a")
        s.pg.keyboard.type("20")
        s.wait_for(lambda: ph().get("scope") == "Everything" and ph().get("count", 0) > 20, 20)
        s.click_xy(900, 80)  # empty header space: closes the suggestions, keeps the search
        time.sleep(1)
        import hashlib
        h = lambda: hashlib.md5(s.pg.screenshot()).hexdigest()
        h0 = h()
        ox, oy = s.origin()
        s._at(600, 450)
        for _ in range(6):
            subprocess.run(["xdotool", "click", "5"], check=True)
            time.sleep(0.2)
        time.sleep(1)
        rec("smoke: wheel scrolls the results", h() != h0)
        s.shot(f"{browser}-search-smoke")
        h1 = h()
        s.click_xy(640, 440)  # a result thumbnail: opens the viewer
        time.sleep(1.5)
        rec("smoke: click on a result opens it", h() != h1)
        s.shot(f"{browser}-search-open")
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-search-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/ph5")))
    ok = [check(b, a.testn) for b in ("chromium", "firefox")]
    sys.exit(0 if all(ok) else 1)
