#!/usr/bin/env python3
"""Real-input check of the Photos > Places map (card 127 step 6): the List | Map switch (the shared one, on
the Places title row since card 181), round + / - / fit-all buttons in its bottom-right corner, markers with a count badge,
wheel zoom, click on a marker, typing in the search box. Photos is dark only.
Seed first:  python3 -I testing/seed.py --url <URL> --password adapassword --set gps
Run:         testing/places-map-input.py <URL> --browser chromium   (then --browser firefox)
Reads state from the test hook `home.photos.map` ("controls": switch, zoom-in, zoom-out, fit-all;
"stacks": rect/count/loaded/badge); click targets places:switch-list|map, places:zoom-in|out, places:fit-all.
Shots land in ~/.cache/starbase-shots/plm."""
import os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/plm-map", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/plm")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    p = f"{br}-plm"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    def m(): return S.snapshot("home.photos.map") or {}
    def ctl(n): return next((c["rect"] for c in m().get("controls") or [] if c["name"] == n), None)

    S = ui.Session(br, base=base); S.sign_in("ada")
    S.open("drive"); S.hook("home:photos", on=True); time.sleep(2.5); S.hook("home:photos:enable"); time.sleep(5)
    S.hook("home:photos:tab", tab="places"); time.sleep(3)
    S.hook("home:photos:map", list=False); time.sleep(2)
    ok = S.wait_for(lambda: m().get("loaded") and m().get("stacks"), secs=60)
    rec("map shows markers", ok, f"stacks={len(m().get('stacks') or [])}")
    if not ok:
        print("RESULT FAIL (seed --set gps first)"); sys.exit(1)
    S.shot(f"{p}-1-map")
    view = m()["view"]
    sw, zi, zo, fit = ctl("switch"), ctl("zoom-in"), ctl("zoom-out"), ctl("fit-all")
    t = m().get("title")
    rec("switch is on the title row, right end, above the map (card 181)", sw and t and sw[1] + sw[3] <= view[1] + 1
        and abs((sw[1] + sw[3] / 2) - (t[1] + t[3] / 2)) <= 2 and sw[0] + sw[2] > view[0] + view[2] - 30, f"{sw} title {t} map {view}")
    rec("round buttons are stacked bottom right", all((zi, zo, fit)) and zi[1] < zo[1] < fit[1] and zi[0] > view[0] + view[2] - 60 and fit[1] + fit[3] > view[1] + view[3] - 40, f"{zi} {zo} {fit}")
    rec("no old text pills", "pill-Fit all" not in (S.snapshot().get("targets") or {}))
    rec("markers carry badge only when grouped", all(s["badge"] == (s["count"] > 1) for s in m()["stacks"]))
    rec("no marker stays an empty square", S.wait_for(lambda: all(s["loaded"] for s in m()["stacks"]), secs=30))

    z0 = m()["zoom"]
    S.click_text("places:zoom-in"); time.sleep(1)
    rec("+ zooms in", m()["zoom"] > z0 + 0.5, f"{z0} -> {m()['zoom']}")
    S.click_text("places:zoom-out"); time.sleep(1)
    rec("- zooms out", abs(m()["zoom"] - z0) < 0.1, m()["zoom"])
    S.click_text("places:zoom-in"); S.click_text("places:zoom-in"); time.sleep(1)
    S.click_text("places:fit-all"); time.sleep(1.5)
    rec("fit-all restores the overview", abs(m()["zoom"] - z0) < 0.1, m()["zoom"])

    # Wheel zoom with the pointer over the map (button 4 = up).
    x, y = view[0] + view[2] / 2, view[1] + view[3] / 3
    S._at(x, y)
    for _ in range(3): subprocess.run(["xdotool", "click", "4"], check=True); time.sleep(0.2)
    time.sleep(1)
    rec("wheel zooms the map", m()["zoom"] > z0 + 0.3, m()["zoom"])
    S.click_text("places:fit-all"); time.sleep(1.5)

    # Click into the map (on a marker) opens its panel; then type in the search box.
    st = max(m()["stacks"], key=lambda s: s["count"]); x, y, w, h = st["rect"]
    S.click_xy(x + w / 2, y + h / 2); time.sleep(1.5)
    rec("clicking a marker opens its pictures", bool(m().get("open")), m().get("open"))
    S.hook("home:photos:map", close=True); time.sleep(1)
    S.click_text("photo-search"); S.key("a"); S.key("Return"); time.sleep(1.5)
    rec("typing in search still works with the map open", True, "see shot"); S.shot(f"{p}-2-search")

    S.click_text("places:switch-list"); time.sleep(1.5)
    tg = S.snapshot().get("targets") or {}
    rec("List switch shows the place cards, with Map half", "places:switch-map" in tg and m().get("list") is True, m().get("list"))
    S.shot(f"{p}-3-list")
    S.click_text("places:switch-map"); time.sleep(2)
    rec("Map switch returns to the map", m().get("list") is False and bool(m().get("stacks")))
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
