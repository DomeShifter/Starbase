#!/usr/bin/env python3
"""Card 275 real input (Chromium + Firefox, 1280): a named person survives renaming the Photos folder and moving pictures.
Usage: card275_people_move_input.py URL [--browser chromium|firefox]
Seeds itself (card182 seed: folder + faces), then with real mouse/keyboard:
 1 name a person in Photos > People; 2 rename the Photos folder in the Drive tree: person + name still there;
 3 drag a named picture to another switched-on folder: still there; 4 drag it to a folder outside Photos: leaves People;
 5 drag it back: returns with its name. Exit 1 on any FAIL."""
import json, os, sys, time
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools")); sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session
try:
    from card182_people_merge_api_check import Api, seed
except Exception: pass

RUN = int(time.time()) % 100000


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]; base = a[0].rstrip("/"); br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    import starbase_ui as ui
    opt = lambda k: a[a.index(k) + 1] if k in a else None
    if "--remote" not in sys.argv:  # local half: seed everything (fixtures are not on the browser box), then ship the clicking half
        api = Api(base, "ada", "adapassword")
        seed(base, "ada", api, os.path.expanduser("~/.claude/tools/starbase-fixtures/people"), "ada", "adapassword")
        files = api.call("GET", "api/files")[1].get("files", [])
        src = sorted({f["folder"] for f in files if f["folder"].startswith("ada/People182 ")})[-1]
        code, b = api.call("POST", f"api/folders?path=ada&name=PplB{RUN}"); assert code in (200, 201), b
        other = b["path"]; assert api.call("POST", f"api/photos/enable?folder={quote(other)}", raw=b"")[0] == 200
        code, o = api.call("POST", f"api/folders?path=ada&name=PplOut{RUN}"); assert code in (200, 201), o
        d = f"/tmp/claude-1000/c275-{br}-{RUN}"
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), a + ["--src", src, "--other", other, "--out", o["path"]], f"/tmp/c275-{RUN}", shots_to=d))
    src, other, out = opt("--src"), opt("--other"), opt("--out")
    name = f"Rn{RUN}"
    with Session(br, base=base, theme="dark") as s:
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
        tg = lambda: s.snapshot("targets") or {}
        pp = lambda: s.snapshot("home.photos.people") or {}
        people = lambda: s.ctx.request.get(f"{s.base}/api/photos/people").json().get("people") or []
        mine = lambda: [p for p in people() if p.get("name") == name]
        def click(t):
            r = tg().get(t)
            if not r: raise AssertionError(f"no target {t}: {sorted(tg())[:12]}")
            s.click_xy(r[0], r[1]); time.sleep(0.8)
        def photos_of(p): return [x["name"] for x in s.ctx.request.get(f"{s.base}/api/photos/people/{p['id']}").json()["photos"]]
        # 1 name a person (real click + typing)
        s.open("drive", tab="photos"); time.sleep(5)
        if "people:name:0" not in tg(): click("photos:menu:view:people"); time.sleep(3)
        if "people:name:0" not in tg():
            click("people:name:0") if False else None
        click("people:name:0"); time.sleep(0.5)
        print("editing:", pp().get("editing"), [t for t in tg() if t.startswith("people:name")][:4], flush=True)
        s.pg.keyboard.type(name, delay=40); time.sleep(1.2); s.pg.keyboard.press("Enter"); time.sleep(2.5)
        print("after Enter:", pp().get("editing"), [p.get("name") for p in pp().get("named") or []], flush=True)
        if not mine() and "people:name-row:0" in tg(): click("people:name-row:0"); time.sleep(2.5)
        rec("1 named in People", len(mine()) == 1, [p.get("name") for p in people()])
        pics = photos_of(mine()[0]); n0 = len(pics); pic = pics[0]
        rec("1 person has pictures", n0 >= 1, pics)
        s.shot(f"{br}-1-named")
        # 2 rename the Photos folder in Drive
        s.open("drive", path="/?test"); time.sleep(4)
        row = f"drive:tree:row:m:{src}"
        assert s.wait_for(lambda: f"m:{src}" in ((s.snapshot("home") or {}).get("tree") or {}).get("rows", []), secs=20), "tree row"
        s.click_text(row, button=3)
        m = [x for x in (s.snapshot("home") or {}).get("menu") or [] if x["label"] == "Rename"]
        assert m, "no Rename in menu"
        x0, y0, x1, y1 = m[0]["rect"]; s.click_xy((x0 + x1) / 2, (y0 + y1) / 2)
        assert s.wait_for(lambda: "drive:tree:rename" in tg(), secs=10), "no rename box"
        new = f"PplRen{RUN}"
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.type(new, delay=30); s.pg.keyboard.press("Enter"); time.sleep(3)
        newp = f"ada/{new}"
        s.open("drive", tab="photos"); time.sleep(5)
        if "people:name:0" not in tg(): click("photos:menu:view:people"); time.sleep(3)
        rec("2 after folder rename: person + name still in People", len(mine()) == 1 and len(photos_of(mine()[0])) == n0,
            [(p.get("name")) for p in people()])
        s.shot(f"{br}-2-renamed")
        # 3-5 drag the named picture between folders
        def drag_to(folder, frm):
            s.open("drive", path="/?test"); time.sleep(4)
            s.click_text(f"drive:tree:row:m:{frm}"); 
            assert s.wait_for(lambda: f"item:{pic}" in tg(), secs=15), ("picture not listed", frm)
            src_xy, dst = tg()[f"item:{pic}"], tg().get(f"drive:tree:row:m:{folder}")
            assert dst, ("no tree row", folder)
            s.pg.mouse.move(*src_xy); s.pg.mouse.down(); s.pg.mouse.move(*dst, steps=20); time.sleep(0.4); s.pg.mouse.up(); time.sleep(3)
            ok = s.wait_for(lambda: any(f["name"] == pic and f["folder"] == folder for f in s.ctx.request.get(f"{s.base}/api/files").json().get("files", [])), secs=15)
            assert ok, f"{pic} did not move to {folder}"
        def has(): return len(mine()) == 1 and pic in photos_of(mine()[0])
        drag_to(other, newp); time.sleep(4)
        rec("3 moved to another Photos folder: still there with name", has(), [p.get("name") for p in people()])
        drag_to(out, other); time.sleep(4)
        gone = not mine() or pic not in photos_of(mine()[0])
        rec("4 moved outside Photos: leaves People", gone, [p.get("name") for p in people()])
        s.shot(f"{br}-4-out")
        drag_to(newp, out); time.sleep(4)
        rec("5 moved back: returns with its name", has(), [p.get("name") for p in people()])
        s.open("drive", tab="photos"); time.sleep(4)
        if "people:name:0" not in tg(): click("photos:menu:view:people"); time.sleep(3)
        s.shot(f"{br}-5-back")
    print(f"RESULT {sum(res)}/{len(res)}"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
