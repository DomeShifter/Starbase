import sys, json, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run
def bob_view(br, theme, tag, narrow=False):
    with Session(br, testn=3129, theme=theme) as s:
        s.sign_in("bob"); s.open("drive"); time.sleep(3)
        if narrow: s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(2)
        if narrow: s.click_text("workspace:switch") if "drive:extra:Media" not in s.snapshot()["targets"] and "workspace:switch" in s.snapshot()["targets"] else None
        s.click_text("drive:extra:Media"); time.sleep(2)
        t = s.snapshot()["targets"]; assert "item:Holiday" in t and "item:dates-01.jpg" in t, sorted(t)
        if theme == "dark": s.click_text("account:avatar"); s.click_text("Settings\u2026"); s.click_text("tab:Appearance"); s.click_text("appearance:now"); time.sleep(1); s.key("Escape"); time.sleep(1)
        s.right_click_xy(*s._locate("item:dates-01.jpg")); time.sleep(1)
        m = {x["label"]: x for x in s.snapshot()["home"]["menu"]}; print(tag, "menu labels", list(m))
        s.shot(tag + "-ctx"); s.key("Escape"); time.sleep(0.5)
        s.click_text("New"); time.sleep(1); s.shot(tag + "-new"); s.key("Escape")
        if not narrow and theme != "dark":
            s.click_text("bar:logo"); time.sleep(1); s.click_text("bar:app:photos"); time.sleep(5); sn = s.snapshot()
            print(tag, "photos targets", [k for k in sn["targets"] if "photo" in k.lower() or k.startswith("item")][:12]); s.shot(tag + "-photos")
if __name__ == "__main__":
    if "--remote" not in sys.argv:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-probe116b", shots_to=str(Path.home()/".cache/starbase-shots/fo116v8")))
    bob_view("chromium", "dark", "c-dark")
    bob_view("chromium", "light", "c-640", narrow=True)
    bob_view("firefox", "light", "ff")
    print("DONE")
