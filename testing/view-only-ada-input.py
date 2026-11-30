"""PR #365 real input: ada (Can change) renames a file in the shared server folder; Settings > Folders Remove then Undo
restores Can change. Run: view-only-ada-input.py [--width N]  (STARBASE_THEME=light|dark)"""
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
P = "ada/starbase-mounts/Media"
def scroll_to(s, target):
    for _ in range(12):
        if s._locate(target)[1] < 680: break
        subprocess.run(["xdotool", "mousemove", str(WIDTH // 2), "500", "click", "5"], check=True); time.sleep(0.4)
def run(br, theme):
    with Session(br, testn=int(sys.argv[sys.argv.index("--testn") + 1]) if "--testn" in sys.argv else 34, theme=theme) as s:
        sized(s)
        s.sign_in("ada"); s.open("drive"); time.sleep(3)
        if "drive:extra:Media" not in s.snapshot()["targets"]:
            # ada lists the server folder as a Drive folder in Settings > Folders (Add, pick Media, Use here).
            s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders"); time.sleep(1)
            add = f"settings:folders:server:row:{P}:add"  # fresh server, or left over from a run that stopped after Remove
            srv = lambda: next((f for f in (s.snapshot("account.folders") or {}).get("server", []) if f["path"] == P), None)
            assert s.wait_for(lambda: srv() is not None, 15), "server folder not listed"
            if "ada" not in srv()["accounts"]:
                scroll_to(s, add); s.click_text(add); assert s.wait_for(lambda: "ada" in srv()["accounts"], 8); time.sleep(1)
            for _ in range(12): subprocess.run(["xdotool", "mousemove", str(WIDTH // 2), "500", "click", "4"], check=True); time.sleep(0.2)
            s.click_text("settings:folders:drive:add"); time.sleep(1.5)
            pl = (s.snapshot("account.folders") or {}).get("editor", {}).get("places")  # card 116 fix: straight after the owner's Add
            assert pl == ["Media", "Starbase Drive"], ("Look in places", pl); print(br, "Look in places", pl)
            s.click_text("select:settings:folders:drive:place"); time.sleep(1)
            s.click_text("select:settings:folders:drive:place:Media"); time.sleep(1)
            s.click_text("settings:folders:drive:use"); time.sleep(2)
            s.key("Escape"); time.sleep(1)
        assert s.wait_for(lambda: "drive:extra:Media" in s.snapshot()["targets"], 15), "Media not in Drive tree"
        s.click_text("drive:extra:Media"); time.sleep(2)
        t = s.snapshot()["targets"]
        old = "dates-02.jpg" if "item:dates-02.jpg" in t else "aa-dates-02.jpg"  # a run flips it
        new = "aa-dates-02.jpg" if old == "dates-02.jpg" else "dates-02.jpg"
        assert "item:" + old in t, sorted(t)
        for _ in range(3):  # the first right-click can land before the file list has settled
            s.right_click_xy(*s._locate("item:" + old)); time.sleep(1.5)
            if s.snapshot()["home"]["menu"]: break
            s.key("Escape"); time.sleep(1)
        labs = [x["label"] for x in s.snapshot()["home"]["menu"]]; print(br, "ada menu", labs)
        s.shot(f"{br}-{theme}-ada-ctx"); s.click_text("Rename"); time.sleep(1)
        s.key("ctrl+a"); time.sleep(0.5); s.pg.keyboard.type(new, delay=60); s.key("Return"); time.sleep(2)
        t = s.snapshot()["targets"]; assert "item:" + new in t, ("rename failed", sorted(t)); print(br, "renamed", old, "->", new)
        s.shot(f"{br}-{theme}-ada-renamed")
        # smoke (card 109): click into the main content, type, wheel-scroll; each must take effect
        s.pg.mouse.click(WIDTH // 2, 420); time.sleep(0.5)
        s.click_text("drive:search"); time.sleep(0.5); s.pg.keyboard.type("dates-0", delay=60); time.sleep(1.5)
        typed = s.pg.screenshot(); assert any(k.startswith("item:") for k in s.snapshot()["targets"]), "search shows nothing"
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); s.pg.keyboard.press("Escape"); time.sleep(1)
        before = s.pg.screenshot(); s.pg.mouse.move(WIDTH // 2, 450); s.pg.mouse.wheel(0, 700); time.sleep(1)
        assert s.pg.screenshot() != before, "wheel did nothing"; print(br, "smoke ok: click, type, wheel"); s.shot(f"{br}-{theme}-smoke")
        s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders")
        st = lambda: (s.snapshot("account.folders") or {})
        row = lambda: next((f for f in st().get("server", []) if f["path"] == P), None)
        assert s.wait_for(lambda: row() is not None, 15)
        print(br, "row before", json.dumps(row())); r = f"settings:folders:server:row:{P}:remove"
        scroll_to(s, r)
        s.click_text(r); assert s.wait_for(lambda: "ada" not in row()["accounts"], 8), row(); print(br, "removed", json.dumps(row()))
        s.shot(f"{br}-{theme}-removed"); s.click_text("snackbar:action")
        assert s.wait_for(lambda: "ada" in row()["accounts"] and row()["access"] == "change", 8), row(); print(br, "after Undo", json.dumps(row()), json.dumps(st().get("server_undo")))
if __name__ == "__main__":
    if "--remote" not in sys.argv:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-probe116d", shots_to=str(Path.home()/".cache/starbase-shots"/os.environ.get("SLOT", "fo116v8"))))
    run("chromium", THEME); run("firefox", THEME)
