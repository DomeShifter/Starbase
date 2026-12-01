#!/usr/bin/env python3
# Last updated: 2026-11-30T12:00:00Z
"""Real-input check, card 127 step 4: Favourites (left list entry, first Albums card, hover star on grid tiles).
Seed first: python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run: photos_favourites_input.py http://<host>:<port> --browser chromium|firefox
Clicks: hover star on tiles 0 and 1 -> left list "Favourites" -> Albums page -> the Favourites card -> un-star one.
Shots (<browser>-fav-N-*): grid, favourites, albums, back in favourites."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pfav", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/fav")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-fav"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    ph = lambda: S.snapshot("home.photos") or {}
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:folder", path="ada/seed-gps"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(3)
    rec("photos in grid", len(ph().get("items") or []) >= 4, f"count={ph().get('count')}")
    # start clean: un-star leftovers of an earlier run (the other browser) with the same hover star
    for i, x in enumerate(ph().get("items") or []):
        if x.get("starred"): S.click_text(f"photos:tile-star:{i}"); time.sleep(1.5)
    before = (ph().get("favourites") or {}).get("count", 0)
    S.shot(f"{p}-1-grid")
    # 0. empty state (nothing starred yet) in the shared empty-page style
    if before == 0:
        S.click_text("Favourites"); time.sleep(3)
        rec("empty Favourites shows the shared empty page", (ph().get("favourites") or {}).get("view") == "favourites" and ph().get("count") == 0, f"count={ph().get('count')}")
        S.shot(f"{p}-0-empty")
        S.click_text("Photos"); time.sleep(3)
    # smoke: click into the grid, type in search, wheel-scroll (each must take effect)
    tg = lambda: S.snapshot("targets") or {}
    y0 = (tg().get("photos:tile:0") or [0, 0])[1] if isinstance(tg().get("photos:tile:0"), list) else str(tg().get("photos:tile:0"))
    S.pg.mouse.move(700, 500); S.pg.mouse.wheel(0, 2500); time.sleep(1.5)
    y1 = (tg().get("photos:tile:0") or [0, 0])[1] if isinstance(tg().get("photos:tile:0"), list) else str(tg().get("photos:tile:0"))
    rec("smoke: wheel scrolled the grid", y0 != y1, f"{y0} -> {y1}")
    S.pg.mouse.wheel(0, -9000); time.sleep(1)
    S.click_text("photos:tile:1"); time.sleep(2)
    rec("smoke: click on a tile opens the viewer", (ph().get("viewer") or {}).get("index") == 1)
    S.pg.keyboard.press("Escape"); time.sleep(1)
    S.click_text("photo-search"); time.sleep(0.5); S.pg.keyboard.type("zzqq"); time.sleep(2)
    rec("smoke: typing reached the search", ph().get("query") == "zzqq", str(ph().get("query")))
    for _ in range(4): S.pg.keyboard.press("Backspace")
    time.sleep(1.5)
    # 1. the hover star on the first two tiles (the click lands on the star, not on the picture)
    for i in (0, 1):
        S.click_text(f"photos:tile-star:{i}"); time.sleep(1.5)
    items = ph().get("items") or []
    rec("two tiles starred by the hover star", [x.get("starred") for x in items[:2]] == [True, True], str([x.get("starred") for x in items[:2]]))
    rec("clicking the star did not open the picture", ph().get("viewer") is None)
    rec("favourites count +2", (ph().get("favourites") or {}).get("count") == before + 2, str(ph().get("favourites")))
    # 2. the left list entry
    S.click_text("Favourites"); time.sleep(4)
    f = ph()
    rec("Favourites view open", (f.get("favourites") or {}).get("view") == "favourites" and (f.get("albums") or {}).get("tab") == "favourites", str(f.get("favourites")))
    rec("only starred shown", f.get("count") == before + 2 and all(x.get("starred") for x in f.get("items") or []), f"count={f.get('count')}")
    S.shot(f"{p}-2-favourites")
    S.click_text("photos:tile:0"); time.sleep(2)
    rec("a favourite opens like any picture", (ph().get("viewer") or {}).get("index") == 0)
    S.pg.keyboard.press("Escape"); time.sleep(1)
    # 3. Albums: Favourites is the first card, count and cover
    reqs = []
    S.pg.on("request", lambda r: reqs.append(r.url) if "api/photos?all=1" in r.url else None)
    S.click_text("Albums"); time.sleep(4)
    fv = (ph().get("albums") or {}).get("favourites") or {}
    rec("Albums card counts favourites", fv.get("count") == before + 2 and bool(fv.get("cover")), str(fv))
    S.shot(f"{p}-3-albums")
    S.click_text("Photos"); time.sleep(3); n1 = len(reqs)
    S.click_text("Albums"); time.sleep(3)
    rec("reopening Albums does not fetch the library again", len(reqs) == n1, f"library requests after first open={n1} after second={len(reqs)}")
    S.click_text("album-card:Favourites"); time.sleep(4)
    rec("the card opens the Favourites view", (ph().get("albums") or {}).get("tab") == "favourites" and ph().get("count") == before + 2)
    # 4. un-star from the favourites grid: the tile leaves
    S.click_text("photos:tile-star:0"); time.sleep(3)
    rec("un-starred picture left the grid", ph().get("count") == before + 1, f"count={ph().get('count')}")
    S.shot(f"{p}-4-favourites-after")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
