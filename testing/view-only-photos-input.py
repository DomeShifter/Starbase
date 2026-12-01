"""PR #365 real input: bob (Can view) picks the shared server folder for Photos and sees its pictures, no "Turn on";
ada's own Photos folders are unchanged. Run: view-only-photos-input.py [--width N]  (STARBASE_THEME=light|dark)"""
import sys, json, time, subprocess
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run
import os
THEME = os.environ.get("STARBASE_THEME") or "light"   # real light/dark for both browsers (Session(theme=...))
WIDTH = int(sys.argv[sys.argv.index("--width") + 1]) if "--width" in sys.argv else 1280
def sized(s):
    if WIDTH != 1280: s.pg.set_viewport_size({"width": WIDTH, "height": 800}); time.sleep(1.5)
    return s
FOLDER = "Media"
def reach(s, name, bottom=700):
    for _ in range(12):
        x, y = s._locate(name)
        if y < bottom: return
        subprocess.run(["xdotool", "mousemove", str(WIDTH // 2), "500", "click", "5"], check=True); time.sleep(0.4)
    raise AssertionError(name)
def ada_photos(br):
    with Session(br, testn=int(sys.argv[sys.argv.index("--testn") + 1]) if "--testn" in sys.argv else 34, theme=THEME) as s:
        sized(s)
        s.sign_in("ada"); s.open("drive"); s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders"); time.sleep(2)
        return json.dumps((s.snapshot("account.folders") or {}).get("photos"), sort_keys=True)
def bob(br, tag):
    with Session(br, testn=int(sys.argv[sys.argv.index("--testn") + 1]) if "--testn" in sys.argv else 34, theme=THEME) as s:
        sized(s)
        s.sign_in("bob"); s.open("drive"); time.sleep(3)
        s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders"); time.sleep(2)
        st = lambda: (s.snapshot("account.folders") or {})
        for r in [r for r in st().get("photos", [])]:
            ok_t = f"settings:folders:photos:remove-ok:{r['path']}"
            for _ in range(3):
                reach(s, f"settings:folders:photos:remove:{r['path']}"); s.click_text(f"settings:folders:photos:remove:{r['path']}"); time.sleep(1.2)
                if ok_t in s.snapshot("targets"): break
            s.click_text(ok_t); time.sleep(1)
        print(tag,"T",sorted(k for k in s.snapshot("targets") if "photos" in k), json.dumps(st().get("photos")));  s.shot(tag+"-folders"); reach(s, "settings:folders:photos:add"); s.click_text("settings:folders:photos:add"); assert s.wait_for(lambda: (st().get("editor") or {}).get("places"), 8)
        s.click_text("select:settings:folders:photos:place"); time.sleep(0.6)
        for _ in range(2):
            if st()["editor"].get("place_label") == FOLDER: break
            x, y = s._locate("select:settings:folders:photos:place"); s.click_xy(x, y + 40); time.sleep(1)
        print(tag, "place", st()["editor"].get("place_label"), st()["editor"].get("will_use"), st()["editor"].get("places"))
        s.shot(tag + "-picker")
        reach(s, "settings:folders:photos:use"); s.click_text("settings:folders:photos:use"); time.sleep(2)
        print(tag, "photos rows", json.dumps(st().get("photos")))
        s.key("Escape"); time.sleep(1.5)
        s.open("drive", tab="photos"); time.sleep(4)
        if not s.snapshot("home.photos.count") and "empty:Show all photos" in s.snapshot("targets"): s.click_text("empty:Show all photos")
        ok = s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 12, 90)
        sn = s.snapshot(); t = sn["targets"]
        print(tag, "count", s.snapshot("home.photos.count"), "Turn on shown:", "empty:Turn on" in t, "empty offers", json.dumps(sn["home"]["photos"].get("empty"))[:200])
        s.shot(tag + "-photos")
        assert ok and "empty:Turn on" not in t, f"{tag}: bob sees no pictures / Turn on shown"
        # smoke: wheel-scroll Photos
        y0 = s.pg.screenshot(); s.pg.mouse.move(WIDTH // 2, 450); s.pg.mouse.click(WIDTH // 2, 450); s.pg.keyboard.press("Escape"); s.pg.mouse.wheel(0, 600); time.sleep(1)
        print(tag, "smoke-scroll-changed", s.pg.screenshot() != y0)
if __name__ == "__main__":
    if "--remote" not in sys.argv:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-probe116c", shots_to=str(Path.home()/".cache/starbase-shots"/os.environ.get("SLOT", "fo116v8"))))
    a0 = ada_photos("chromium"); print("ADA before", a0)
    for br in ("chromium", "firefox"):
        bob(br, br)
    a1 = ada_photos("chromium"); print("ADA after", a1, "unchanged:", a0 == a1)
