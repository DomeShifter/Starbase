"""PR #365 real input: ada (Can change) renames a file in the shared server folder; Settings > Folders Remove then Undo
restores Can change. Run: view-only-ada-input.py"""
import sys, json, time, subprocess
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run
P = "ada/starbase-mounts/Media"
def run(br, theme):
    with Session(br, testn=29, theme=theme) as s:
        s.sign_in("ada"); s.open("drive"); time.sleep(3)
        print(br, "targets", [k for k in s.snapshot()["targets"] if "Media" in k or "extra" in k]); s.click_text("drive:extra:Media"); time.sleep(2)
        t = s.snapshot()["targets"]; assert "item:dates-01.jpg" in t, sorted(t)
        old = "dates-01.jpg"; new = "dates-01b.jpg"
        s.right_click_xy(*s._locate("item:" + old)); time.sleep(1)
        labs = [x["label"] for x in s.snapshot()["home"]["menu"]]; print(br, "ada menu", labs)
        s.shot(f"{br}-{theme}-ada-ctx"); s.click_text("Rename"); time.sleep(1)
        s.key("ctrl+a"); s.pg.keyboard.type(new); s.key("Return"); time.sleep(2)
        t = s.snapshot()["targets"]; assert "item:" + new in t, ("rename failed", sorted(t)); print(br, "renamed", old, "->", new)
        s.shot(f"{br}-{theme}-ada-renamed")
        s.click_text("account:avatar"); s.click_text("Settings…"); s.click_text("tab:Folders")
        st = lambda: (s.snapshot("account.folders") or {})
        row = lambda: next((f for f in st().get("server", []) if f["path"] == P), None)
        assert s.wait_for(lambda: row() is not None, 15)
        print(br, "row before", json.dumps(row())); r = f"settings:folders:server:row:{P}:remove"
        for _ in range(12):
            if s._locate(r)[1] < 680: break
            subprocess.run(["xdotool", "mousemove", "640", "500", "click", "5"], check=True); time.sleep(0.4)
        s.click_text(r); assert s.wait_for(lambda: not row()["given"], 8), row(); print(br, "removed", json.dumps(row()))
        s.shot(f"{br}-{theme}-removed"); s.click_text("snackbar:action")
        assert s.wait_for(lambda: row()["given"], 8), row(); print(br, "after Undo", json.dumps(row()), json.dumps(st().get("server_undo")))
if __name__ == "__main__":
    if "--remote" not in sys.argv:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-probe116d", shots_to=str(Path.home()/".cache/starbase-shots/fo116v4")))
    run("chromium", "light"); run("firefox", "dark")
