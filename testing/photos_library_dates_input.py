#!/usr/bin/env python3
# Last updated: 2026-11-30T08:46:56Z
"""Real-input check of the Photos library dates (card 127 step 2): day headings, select-a-day, the
year/month slider, the folder filter, and Timeline gone from the left list.
Run:  photos_library_dates_input.py http://<host>:<port> --browser chromium|firefox
Seed first: testing/seed.py --url <ready: URL> --password adapassword --set dates (and --set gps for a second folder).
Steps (as ada, Photo Mode on, Photos tab):
 1. home.photos.library: dated=true, groups non-empty, the last group is "No date" only if such pictures exist,
    headings on screen non-empty; the left list has no "Timeline" target.
 2. Click the tick of the first visible day (target photos:day:<n>): library.selected rises by that day's count;
    click again: back to the baseline.
 3. Press the slider (target photos:scrubber) at 90% of its height: library.offset grows; at 5%: offset drops.
 4. Folder filter (photos:folder-filter): pick ada/seed-dates -> library.folderFilter.current is that folder,
    groups still have headings (dated=true); pick "All folders" -> current == root.
 5. Smoke: click a tile (photos:tile:0) opens the viewer, Escape closes it; wheel-scroll over the grid moves offset.
 6. home:photos:tab tab=timeline opens Photos (the old route still works).
Screenshots: <browser>-dates-1-grid, -2-day-ticked, -3-scrubbed, -4-folder (dark only: Photos is dark only)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui
def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/pld", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/ph2")))
def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def lib(): return (S.snapshot("home.photos") or {}).get("library") or {}
    def rect(t): return (S.snapshot("targets") or {}).get(t)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:photos", on=True); time.sleep(2.5)
    S.hook("home:photos:tab", tab="photos"); time.sleep(4)
    if not lib().get("groups") and "empty:ask:main" in (S.snapshot("targets") or {}): S.click_text("empty:ask:main"); time.sleep(6)  # first-run "Show this folder as photos?" card (no target name: fixed spot)
    S.wait_for(lambda: lib().get("groups"), secs=8)
    if not lib().get("groups") and "empty:Show all photos" in (S.snapshot("targets") or {}): S.click_text("empty:Show all photos"); time.sleep(4)  # root folder is empty: "Show all photos"
    S.wait_for(lambda: lib().get("groups"), secs=30)
    L = lib(); groups = L.get("groups") or []
    rec("1 dated with headings", L.get("dated") is True and len(groups) > 0 and len(L.get("headings") or []) > 0, f"groups={groups[:4]}")
    nodate = [g for g in groups if g[0] == "No date"]
    rec("1 No date only last", not nodate or groups[-1][0] == "No date", f"nodate={nodate}")
    rec("1 Timeline gone from the left list", "Timeline" not in (S.snapshot("targets") or {}))
    S.shot(f"{br}-dates-1-grid")
    ticks = L.get("dayTicks") or []
    if ticks:
        t = ticks[0]; n = dict((g[0], g[1]) for g in groups).get(t["label"], 0); before = L.get("selected", 0)
        r = t["rect"]; S.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(1)
        after = lib().get("selected", 0)
        rec("2 tick selects the day", after - before == n and n > 0, f"{before}->{after}, day has {n}")
        S.shot(f"{br}-dates-2-day-ticked")
        S.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2); time.sleep(1)
        rec("2 tick again clears it", lib().get("selected", 0) == before)
    else:
        rec("2 a day tick is on screen", False, "no dayTicks")
    sc = L.get("scrub")
    if sc and L.get("total", 0) > 0:
        x = (sc[0] + sc[2]) / 2; o0 = lib().get("offset", 0)
        S.click_xy(x, sc[1] + 0.9 * (sc[3] - sc[1])); time.sleep(1.5); o1 = lib().get("offset", 0)
        S.shot(f"{br}-dates-3-scrubbed")
        S.click_xy(x, sc[1] + 0.05 * (sc[3] - sc[1])); time.sleep(1.5); o2 = lib().get("offset", 0)
        rec("3 slider jumps down then up", o1 > o0 and o2 < o1, f"{o0}->{o1}->{o2}")
        # Timing (for the PR notes): click the slider at 5 spots, time until the grid has moved there.
        ms = []
        for f in (0.3, 0.7, 0.5, 0.95, 0.1):
            was = lib().get("offset", 0); t = time.time(); S.click_xy(x, sc[1] + f * (sc[3] - sc[1]))
            S.wait_for(lambda: lib().get("offset", 0) != was, secs=5); ms.append(int((time.time() - t) * 1000))
        print("SCRUB ms (click to moved, incl. snapshot round trip):", ms, "pictures", L.get("total"), flush=True)
    else:
        rec("3 slider shown", False, f"scrub={sc}")
    ff = L.get("folderFilter") or {}
    want = next((o for o in ff.get("options") or [] if o.endswith("seed-dates")), None)
    if want:
        S.click_text("photos:folder-filter"); time.sleep(1); S.click_text(f"photos:folder-filter:{want}"); time.sleep(4)
        L2 = lib(); rec("4 narrowed to the folder", (L2.get("folderFilter") or {}).get("current") == want and L2.get("dated") and len(L2.get("groups") or []) > 0, str((L2.get("folderFilter") or {}).get("current")))
        S.shot(f"{br}-dates-4-folder")
        print("scope before All folders:", (S.snapshot("home.photos") or {}).get("scope"), flush=True)
        S.click_text("photos:folder-filter"); time.sleep(1); S.click_text(f"photos:folder-filter:{ff.get('root')}"); time.sleep(4)
        L3 = lib(); n3 = sum(g[1] for g in L3.get("groups") or [])
        rec("4 All folders again shows every photo", (L3.get("folderFilter") or {}).get("all") is True and n3 > 0 and n3 == sum(g[1] for g in L.get("groups") or [])
            and "empty:Show all photos" not in (S.snapshot("targets") or {}), f"photos={n3} scope={(S.snapshot('home.photos') or {}).get('scope')}")
    else:
        rec("4 folder filter lists seed-dates", False, f"options={ff.get('options')}")
    # Smoke: click into the content, type in search, wheel-scroll (each asserted).
    def tiles(): return sorted(k for k in (S.snapshot("targets") or {}) if k.startswith("photos:tile:"))
    sc = lib().get("scrub")
    if sc: S.click_xy((sc[0] + sc[2]) / 2, sc[1] + 2); time.sleep(1.5)  # back to the top so a tile is on screen
    S.wait_for(tiles, secs=10); tl = tiles()
    rec("5 a tile is on screen", bool(tl), f"{len(tl)} tiles; targets={sorted(S.snapshot('targets') or {})[:14]} off={lib().get('offset')}")
    if tl:
        S.click_text(tl[0]); time.sleep(2)
        rec("5 click opens the viewer", bool((S.snapshot("home.photos") or {}).get("viewer")))
        S.key("Escape"); time.sleep(1)
        rec("5 Escape closes the viewer", not (S.snapshot("home.photos") or {}).get("viewer"))
    S.click_text("photo-search"); time.sleep(0.5); S.pg.keyboard.type("seed"); time.sleep(2)
    q = (S.snapshot("home.photos") or {}).get("query")
    rec("5 typing reaches the search box", q == "seed", f"query={q!r}")
    S.click_text("photo-search"); S.key("Control+a"); S.key("BackSpace"); time.sleep(1.5)
    o0 = lib().get("offset", 0)
    S.pg.mouse.move(700, 400); S.pg.mouse.wheel(0, 600); time.sleep(1.5)
    rec("5 wheel scrolls the grid", lib().get("offset", 0) > o0, f"{o0}->{lib().get('offset')}")
    S.hook("home:photos:tab", tab="timeline"); time.sleep(2)
    rec("6 old timeline route opens Photos", lib().get("dated") is True)
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)
if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
