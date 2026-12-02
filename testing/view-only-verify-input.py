import sys, os, json, time, subprocess
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run
def fit(s, name):
    for _ in range(20):
        x, y = s._locate(name)
        if 260 < y < 680:
            return
        b = "5" if y >= 680 else "4"
        subprocess.run(["xdotool", "mousemove", str(WIDTH // 2), "500", "click", b], check=True); time.sleep(0.4)
    raise AssertionError(f"{name} not reachable y={y}")
P = "ada/starbase-mounts/Media"
if __name__ == "__main__":
    if "--remote" not in sys.argv:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-probe116", shots_to=str(Path.home()/".cache/starbase-shots/fo116v8")))
    with Session("chromium", testn=3129) as s:
        s.sign_in("ada"); s.open("drive")
        s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders")
        st = lambda: (s.snapshot("account.folders") or {})
        assert s.wait_for(lambda: any(f["path"] == P for f in st().get("server", [])), 15), st()
        print("scroll0", st().get("scroll"))
        for n in range(6):
            subprocess.run(["xdotool", "mousemove", str(WIDTH // 2), "500", "click", "5"], check=True); time.sleep(0.4)
        print("scroll after wheel", st().get("scroll"))
        print(json.dumps(st().get("server")))
        for t in (f"settings:folders:server:row:{P}:add", f"settings:folders:server:row:{P}:add:bob"):
            if t not in s.snapshot("targets"): continue
            fit(s, t); print("box", s._locate(t)); s.shot("pre-add"); s.click_text(t); time.sleep(2.5); s.shot("post-add")
            print("after", t[-12:], json.dumps(st().get("server")), s.snapshot("snackbar"), [k for k in s.snapshot("targets") if "server" in k])
        print(json.dumps(st().get("server")))
        t = f"settings:folders:server:row:{P}:bob:edit"
        if "Can view" not in json.dumps(s.snapshot("account.folders")) and not st()["server"][0]["viewers"]: fit(s, t); s.click_text(t); time.sleep(1.5)
        print(json.dumps(st().get("server")), (s.snapshot("snackbar")))
        s.shot("ada-folders")
    with Session("chromium", testn=3129) as s:
        s.sign_in("bob"); s.open("drive"); time.sleep(3)
        s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders"); time.sleep(2)
        sn = s.snapshot()
        print("BOB notes", (sn.get("account") or {}).get("folders", {}).get("notes"), "drive", json.dumps((sn["account"]["folders"]).get("drive")))
        print("BOB TARGETS", sorted(k for k in sn["targets"] if "notice" in k or "folders" in k))
        s.shot("bob-folders")
        s.click_text("settings:folders:drive:add"); time.sleep(1.5)
        ed = lambda: (s.snapshot("account.folders") or {}).get("editor")
        print("ED", json.dumps(ed())[:500])
        print("ED TARGETS", sorted(k for k in s.snapshot("targets") if "drive" in k or "place" in k))
        s.click_text("select:settings:folders:drive:place"); time.sleep(0.6)
        x, y = s._locate("select:settings:folders:drive:place"); s.click_xy(x, y + 40); time.sleep(1)
        print("PLACE", ed()["place_label"], ed()["will_use"])
        s.click_text("settings:folders:drive:use"); time.sleep(2)
        s.pg.keyboard.press("Escape"); time.sleep(1.5)
        sn = s.snapshot()
        print("BOBDRIVE", sorted(k for k in sn["targets"] if k.startswith(("item:", "Media", "New", "workspace"))), list(sn["home"].keys())[:30])
        print("NOTE", (sn["account"]["folders"]).get("notes"))
        s.shot("bob-drive")
        for nm in ("Media",):
            if nm in sn["targets"]: s.click_text(nm); time.sleep(2)
        sn = s.snapshot()
        print("INMEDIA", sorted(k for k in sn["targets"] if k.startswith(("item:", "New"))), json.dumps(sn["home"].get("files"))[:300])
        s.shot("bob-media")
        sn = s.snapshot(); print("FOLDERS", [k for k in sn["targets"] if k.startswith("item:")])
        s.right_click_xy(*s._locate("item:notes.txt")); time.sleep(1); sn = s.snapshot()
        print("CTX", json.dumps(sn["home"].get("menu"))[:600], [k for k in sn["targets"] if k.startswith(("menu", "ctx", "Paste", "Rename", "Delete", "Download", "Open"))], sn.get("tooltips")); s.shot("bob-ctx")
        s.key("Escape"); s.right_click_xy(700, 500); time.sleep(1); sn = s.snapshot()
        print("CTX-BG", [k for k in sn["targets"] if k.startswith(("menu", "ctx", "Paste", "New"))]); s.shot("bob-ctxbg"); s.key("Escape")
        s.click_text("New"); time.sleep(1); s.shot("bob-new")
        s.key("Escape"); s.click_text("bar:logo"); time.sleep(1); s.click_text("bar:app:photos"); time.sleep(4); sn = s.snapshot()
        print("PHOTOS", json.dumps(sn.get("photos"))[:500]); s.shot("bob-photos")
