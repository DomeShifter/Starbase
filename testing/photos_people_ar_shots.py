#!/usr/bin/env python3
# Last updated: 2026-12-02T08:32:33Z
"""Screens for the People adversarial review (card 182): off page, loading, list, person page, naming,
More menu, Merge with… picker, at 1280 / 960 / 640, plus a smoke check (click, type, wheel-scroll).
  photos_people_ar_shots.py http://<host>:<port> --browser chromium|firefox --pics DIR_WITH_JPGS [--user NAME]
Pictures: faces of >= 2 people, >= 2 pictures each. Server with --features ml; the user must own it.
Prints the People API state (named / groups / questions) so the review can cite it. Shots in ./shots."""
import json, os, subprocess, sys, time, glob, urllib.parse
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import starbase_ui as ui
RD = "/tmp/photos-people-ar"
NAME = "Mae Jemison"
WIDTHS = (1280, 960, 640)

def launcher():
    a = sys.argv[1:]; pics = a[a.index("--pics") + 1]; rest = [x for x in a if x not in ("--pics", pics)]
    extra = {os.path.basename(f): open(f, "rb").read() for f in sorted(glob.glob(pics + "/*.jpg"))}
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), rest, RD, pyname="p.py", extra=extra, shots_to=os.path.join(os.getcwd(), "shots")))

def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); pg = S.pg; S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    q = lambda x: urllib.parse.quote(x, safe="")
    pe = lambda: S.snapshot("home.photos.people") or {}
    tg = lambda: S.snapshot("targets") or {}
    api = lambda: pg.request.get(f"{S.base}/api/photos/people").json()
    def shots(name):
        for w in WIDTHS:
            pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5); S.shot(f"{br}-{name}-{w}")
        pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1.5)
    folder = pg.request.post(f"{S.base}/api/folders?path={S.user}&name=PeopleAR%20{br}{int(time.time())}").json()["path"]
    for f in sorted(glob.glob("*.jpg")):
        pg.request.post(f"{S.base}/api/files?name={q(f)}&as_is=1&folder={q(folder)}", data=open(f, "rb").read())
    st0 = lambda: pg.request.get(f"{S.base}/api/photos/faces").json()
    if st0().get("missing"):
        pg.request.post(f"{S.base}/api/photos/faces/models", data="{}")
        S.wait_for(lambda: not st0().get("missing"), secs=600, every=5)
    pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": False}), headers={"Content-Type": "application/json"})
    S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:enable"); time.sleep(8)
    S.hook("home:photos:tab", tab="people"); time.sleep(3)
    t = tg(); rec("off page shown", any(k.startswith("empty:") for k in t), str([k for k in t if k.startswith(("empty", "people"))]))
    shots("1-off")
    S.click_text("empty:Turn on face recognition"); time.sleep(3)  # real click (an API turn-on is not seen by an open page)
    t = tg(); print("AFTER-TURN-ON targets:", [k for k in t if "face" in k.lower() or k.startswith(("settings", "tab"))][:20])
    rec("button turned faces on (or showed the switch)", st0().get("on") is True or any("face" in k.lower() for k in t))
    S.key("Escape"); time.sleep(1)
    pg.request.post(f"{S.base}/api/photos/faces", data=json.dumps({"on": True}), headers={"Content-Type": "application/json"})
    S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(3); S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:tab", tab="people"); time.sleep(2)
    S.shot(f"{br}-2-loading-1280")
    done = S.wait_for(lambda: (lambda p: p.get("all") and p.get("done") == p.get("all"))(api().get("progress") or {}) and (api().get("groups") or api().get("people")), secs=900, every=5)
    rec("faces found", bool(done), json.dumps(api().get("progress")))
    S.hook("home:photos:tab", tab="photos"); time.sleep(1); S.hook("home:photos:tab", tab="people"); time.sleep(4)
    rec("list shows cards without a reload", "person:0" in tg())
    if "person:0" not in tg():
        S.open("drive", path=f"/?test&dir={q(folder)}"); time.sleep(3); S.hook("home:photos", on=True); time.sleep(2); S.hook("home:photos:tab", tab="people"); time.sleep(5)
    v = api(); print("STATE0", json.dumps({"people": [(c["name"], c["count"]) for c in v.get("people", [])], "groups": [(c["id"], c["count"]) for c in v.get("groups", [])], "questions": len(v.get("questions", []))}))
    shots("3-list")
    # Name the first group (click card, click title, type, Enter): the naming screen + the type check.
    t = tg(); rec("card person:0 present", "person:0" in t, str([k for k in t if k.startswith("person")]))
    S.click_text("person:0"); time.sleep(3)
    rec("click opened the person page", "people:title" in tg())
    S.click_text("people:title"); time.sleep(1)
    subprocess.run(["xdotool", "type", "--delay", "60", NAME]); time.sleep(1); S.shot(f"{br}-4-naming-1280")
    S.key("Return"); time.sleep(3)
    rec("typed name saved", S.wait_for(lambda: any(c["name"] == NAME for c in api().get("people", [])), secs=20))
    shots("5-person")
    S.click_text("people:more"); time.sleep(1); shots("6-more")
    S.click_text("people:menu-merge"); time.sleep(2); shots("7-merge")
    v = api(); print("STATE1", json.dumps({"people": [(c["name"], c["count"]) for c in v.get("people", [])], "groups": [(c["id"], c["count"]) for c in v.get("groups", [])], "questions": [(x["name"], x["face"]) for x in v.get("questions", [])]}))
    S.click_text("people:back"); time.sleep(3); shots("8-list-named")
    # Smoke: wheel-scroll the People list at 640 (it overflows there) and check a card moved.
    pg.set_viewport_size({"width": 640, "height": 600}); time.sleep(2)
    keys = [k for k in tg() if k.startswith("person:")]; last = sorted(keys, key=lambda k: int(k.split(":")[1]))[-1] if keys else None
    y0 = (tg().get(last) or [0, 0])[1] if last else None
    S._at(320, 400); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(2)
    y1 = (tg().get(last) or [0, 0])[1] if last else None
    rec("wheel scrolled the People list", last is not None and y0 is not None and y1 is not None and y1 < y0, f"{last} {y0}->{y1}")
    S.shot(f"{br}-9-scrolled-640")
    ok = all(res); print("ALL PASS" if ok else "SOME FAIL", flush=True); S.close(); sys.exit(0 if ok else 1)

if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
