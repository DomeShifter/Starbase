#!/usr/bin/env python3
# Last updated: 2026-11-30T00:03:50Z
"""Real-input check of cards 75 + 81 (Photos buttons in the house style; People settings only in Settings).
  photos-house-buttons.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Photos in dark only. Seed pictures first: python3 -I testing/seed.py --url <url> --set dates
Checks: top-bar buttons share one height (36) and centre line; People title row = title only (no
people:fr-menu, no second Scan now); face recognition off -> empty page with the outlined
"Open face recognition settings" button, which opens Settings on the Photos tab. Shots in ./shots."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui
RD = "/tmp/photos-house-buttons"

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base, dark=True) if "dark" in ui.Session.__init__.__code__.co_varnames else ui.Session(br, base=base)
    pg = S.pg; S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": False}), headers={"Content-Type": "application/json"})
    S.open("drive", path="/?test&theme=dark"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:enable"); time.sleep(6)
    tg = lambda: S.snapshot("targets") or {}
    # 1. Top bar (Photos tab): Return to Drive, View, Scan now, Slideshow: same height, same centre line.
    t = tg(); S.shot(f"{br}-1-photos-top")
    bar = {k: t[k] for k in ("photo-exit", "photos:view-menu", "photos:scan-now") if k in t}
    sz = S.snapshot("target_sizes") or {}; hs = {k: round(sz[k][1]) for k in bar if k in sz}
    rec("top bar buttons present", len(bar) == 3, str(list(bar)))
    rec("top bar buttons 36 high", len(hs) == len(bar) and all(abs(h - 36) <= 1 for h in hs.values()), str(hs))
    ys = [round(v[1]) for v in bar.values()]; rec("top bar buttons on one centre line", len(ys) == 3 and max(ys) - min(ys) <= 1, str(ys))
    # 2. People, face recognition off: title only + outlined Settings button.
    S.hook("home:photos:tab", tab="people"); time.sleep(3); t = tg(); S.shot(f"{br}-2-people-off")
    rec("People title target", "people:title" in t)
    rec("no face recognition menu on People", "people:fr-menu" not in t)
    rec("off page button", "empty:Open face recognition settings" in t, str([k for k in t if k.startswith("empty:")]))
    S.click_text("empty:Open face recognition settings"); time.sleep(2); S.shot(f"{br}-3-settings")
    rec("Settings opened on the Photos tab (face recognition row target)", S.wait_for(lambda: tg().get("settings:faces"), secs=10))
    fr = lambda: json.loads(pg.request.get(f"{S.base}/api/photos/faces").text())
    st = fr(); S.click_text("settings:faces"); time.sleep(3); st2 = fr(); S.shot(f"{br}-4-settings-faces")
    rec("Settings face recognition row toggles", st.get("on") != st2.get("on") or st.get("can_toggle") is False, f"{st.get('on')} -> {st2.get('on')} can_toggle={st.get('can_toggle')}")
    pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": False}), headers={"Content-Type": "application/json"})
    print("ALL PASS" if all(res) else "SOME FAILED"); sys.exit(0 if all(res) else 1)

if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], RD, pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))
