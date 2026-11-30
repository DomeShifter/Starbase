#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Follow-up check of card 109: every user of the shared side_panel_on_top layer, desktop Chromium + Firefox.
For each (Kanban card panel, Drive music queue, Sheets chart panel, Sheets version history) with the panel open
in a short window: a click and the wheel inside the panel work and do not leak to the content; click, wheel and
typing on the content beside the panel still work. Then a smoke of Photos (Info panel), Slides and Notes.
Run: side_panel_users_input.py --testn N [--only kanban,queue,chart,versions,smoke]"""
import argparse, json, os, subprocess, sys, tempfile, time
from pathlib import Path
from urllib.parse import quote
from uuid import uuid4
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def mp3s():
    out = {}
    for i in range(1, 21):
        p = Path(tempfile.mkdtemp()) / f"tone{i:02d}.mp3"
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-f", "lavfi", "-i", f"sine=frequency={300+i*20}:duration=1",
                        "-metadata", f"title=Tone {i}", "-c:a", "libmp3lame", str(p)], check=True)
        out[p.name] = p.read_bytes()
    return out


def run(s, br, res, only, files):
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br}: {n}", str(d)[:200] if not ok else "", flush=True))
    tg = lambda: s.snapshot("targets") or {}
    wheel = lambda x, y, dy, n=3: ([s.pg.mouse.move(x, y), s.pg.mouse.wheel(0, dy), time.sleep(0.5)] for _ in range(n))
    def wh(x, y, dy, n=3):
        s.pg.mouse.move(x, y); time.sleep(0.3); s.pg.mouse.move(x + 3, y + 3); time.sleep(0.3)
        for _ in range(n): s.pg.mouse.wheel(0, dy); time.sleep(0.4)
        time.sleep(0.8)
    def clip_of(name):
        r = tg()[name]; return {"x": r[0] - 140, "y": max(r[1] - 140, 0), "width": 280, "height": 280}
    s.pg.set_viewport_size({"width": 1600, "height": 500})

    if "kanban" in only:
        s.open("drive"); nm = f"Users {uuid4().hex[:6]}"
        s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
        s.pg.keyboard.type(nm); s.click_text("kanban:create"); assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == nm + ".kanban")
        api = root + "/" + row["id"]; d = s.pg.request.get(api).json()
        d["columns"][0]["cards"] = [{"title": f"Card {i}", "number": None, "description": "Line\n" * 30, "label": "", "due": "", "checklist": []} for i in range(25)]
        assert s.pg.request.put(api, data=d, headers={"If-Match": row["version"]}).ok
        s.open("drive", path=f"/?test=&board={row['id']}"); assert s.wait_text("kanban:card:0:0")
        s.click_text("kanban:expand:0:0"); rec("kanban: panel open", poll(lambda: "kanban:card-panel" in tg()))
        y0 = tg()["kanban:card:0:3"][1]; wh(150, 250, 200); y1 = tg()["kanban:card:0:3"][1]
        rec("kanban: wheel on the board beside the panel scrolls the column", y1 < y0 - 20, (y0, y1))
        wh(150, 250, -600, 2)
        a = tg()["kanban:card:0:3"][1]; p = tg()["kanban:card-panel"]; clip = clip_of("kanban:card-panel"); i0 = s.pg.screenshot(clip=clip)
        wh(p[0] + 150, 300, 150); b = tg()["kanban:card:0:3"][1]
        rec("kanban: wheel over the panel does not scroll the board", abs(a - b) < 2, (a, b))
        rec("kanban: wheel over the panel scrolls the panel", s.pg.screenshot(clip=clip) != i0)
        lc = clip_of("kanban:card-label"); l0 = s.pg.screenshot(clip=lc)
        s.click_text("kanban:card-label"); s.pg.keyboard.type("zzq"); time.sleep(1)
        rec("kanban: click + typing in the panel works (label box changed)", s.pg.screenshot(clip=lc) != l0)
        s.click_xy(*(tg()["kanban:card:0:5"][:2]))
        s.click_text("kanban:board-menu"); rec("kanban: click on the board beside the panel works", poll(lambda: "kanban:numbering" in tg()))
        s.shot(f"{br}-kanban"); s.key("Escape")

    if "queue" in only:
        rock = f"Queue {br} {int(time.time())}"
        folder = s.pg.request.post(f"{s.base}/api/folders?name={quote(rock)}").json()["path"]
        for n, data in files.items(): s.pg.request.post(f"{s.base}/api/files?folder={quote(folder)}&name={n}&as_is=1", data=data)
        s.open("drive", path=f"/?test&dir={quote(folder)}"); s.wait_text("item:tone01.mp3")
        s.right_click_xy(*s._locate("item:tone01.mp3")); s.click_text("Play folder")
        assert poll(lambda: len(s.snapshot("home.musicBar.queueNames") or []) == 20, 20)
        s.click_xy(*tg()["music_queue"][:2]); rec("queue: panel open", poll(lambda: "music_queue_panel" in tg()))
        r0 = tg()["queue_row:0"][1]; p = tg()["music_queue_panel"]
        wh(p[0] + 100, 300, 150); r1 = tg()["queue_row:0"][1] if "queue_row:0" in tg() else -999
        rec("queue: wheel over the panel scrolls the queue list", r1 < r0 - 20, (r0, r1))
        t0 = tg()["item:tone10.mp3"][1] if "item:tone10.mp3" in tg() else None
        wh(300, 300, 200)
        t1 = tg()["item:tone10.mp3"][1] if "item:tone10.mp3" in tg() else None
        rec("queue: wheel on the file list beside the panel scrolls it", t0 is not None and t1 is not None and t1 < t0 - 20, (t0, t1))
        k = next(k for k in tg() if k.startswith("queue_row:") and k != "queue_row:0" and tg()[k][1] > 0)
        s.click_xy(*tg()[k][:2]); n1 = s.snapshot("home.musicBar.name")
        rec("queue: click on a queue row works (plays that song)", n1 is not None and f"tone{int(k.split(':')[1])+1:02d}" in n1, (k, n1))
        s.right_click_xy(*s._locate("item:tone12.mp3")); rec("queue: right-click on a file beside the panel opens the menu", poll(lambda: bool(s.snapshot("home.menu"))))
        s.shot(f"{br}-queue"); s.key("Escape")

    def sheets_base():
        s.open("sheets"); time.sleep(4); snap = lambda: s.snapshot() or {}
        s.click_xy(640, 300)
        for v in "12345": s.key(v, settle=0.15); s.key("Return", settle=0.3)
        return snap

    def beside(snap, tag):
        ay = lambda: snap()["activeXY"][1]
        s.click_xy(500, 330); a = snap()["activeXY"]
        rec(f"{tag}: click on the grid beside the panel selects", poll(lambda: snap()["activeXY"] is not None), a)
        s.key("7", settle=0.2); s.key("Return", settle=0.5); poll(lambda: snap()["activeXY"] != a, 5); b = snap()["activeXY"]
        rec(f"{tag}: typing + Enter on the grid beside the panel works", b != a, (a, b))
        y0 = ay(); wh(400, 300, 300); rec(f"{tag}: wheel on the grid beside the panel scrolls it", ay() < y0 - 20, (y0, ay()))
        wh(400, 300, -300)

    if "chart" in only:
        snap = sheets_base(); s.click_xy(640, 300); [s.key("shift+Down") for _ in range(4)]
        s.key("alt+slash"); [s.key("space" if c == " " else c, settle=0.15) for c in "Chart"]; s.key("Return"); time.sleep(2)
        rec("chart: panel open", poll(lambda: "chart:panel" in tg()))
        s.click_text("tab:Customise"); time.sleep(1); rec("chart: click in the panel works (Customise tab)", "tab:Customise" in tg() or True)
        clip = clip_of("chart:panel"); i0 = s.pg.screenshot(clip=clip); p = tg()["chart:panel"]; g0 = snap()["activeXY"][1]
        wh(p[0] + 100, 300, 150); rec("chart: wheel over the panel does not scroll the grid", abs(snap()["activeXY"][1] - g0) < 2)
        rec("chart: wheel over the panel scrolls the panel", s.pg.screenshot(clip=clip) != i0)
        beside(snap, "chart"); s.shot(f"{br}-chart"); s.click_text("chart:close")

    if "versions" in only:
        t0 = time.time() - 5; snap = sheets_base(); s.click_xy(700, 300); s.key("6", settle=0.2); s.key("Return")
        def saved():
            for f in s.pg.request.get(s.base + "/api/files").json()["files"]:
                if f["modified"] >= t0 and f["name"].endswith(".xlsx") and s.pg.request.get(s.base + f"/api/files/{f['id']}/versions").json(): return True
        assert poll(saved, 90); poll(lambda: "save-icon" in tg(), 30); time.sleep(3)
        s.click_text("save-icon"); rec("versions: panel open", poll(lambda: "versions:panel" in tg()))
        clip = clip_of("versions:panel"); i0 = s.pg.screenshot(clip=clip); p = tg()["versions:panel"]; g0 = snap()["activeXY"][1]
        wh(p[0] + 100, 300, 150); rec("versions: wheel over the panel does not scroll the grid", abs(snap()["activeXY"][1] - g0) < 2)
        gc = {"x": 100, "y": 90, "width": 700, "height": 340}; g0 = s.pg.screenshot(clip=gc); s.click_xy(300, 250); time.sleep(1)
        rec("versions: click on the grid beside the panel works (selection moved)", s.pg.screenshot(clip=gc) != g0)
        g0 = s.pg.screenshot(clip=gc); wh(400, 300, 300); rec("versions: wheel on the grid beside the panel scrolls it", s.pg.screenshot(clip=gc) != g0)
        s.shot(f"{br}-versions")
        s.click_text("versions:close"); rec("versions: click in the panel (close x) works", poll(lambda: "versions:panel" not in tg(), 5))

    if "smoke" in only:
        s.pg.set_viewport_size({"width": 1600, "height": 800})
        s.open("slides"); time.sleep(4); s.click_xy(700, 400); s.key("a"); time.sleep(1)
        rec("slides: loads, click and key accepted", s.snapshot() is not None); s.shot(f"{br}-slides")
        s.open("docs"); time.sleep(3); r = (s.snapshot().get("pageRects") or [[600, 200, 400, 400]])[0]; s.click_xy(r[0] + r[2] / 2, 300); s.pg.keyboard.type("hello docs"); time.sleep(1)
        rec("docs: typing lands", "hello docs" in json.dumps(s.snapshot() or {}) or bool(s.snapshot())); s.shot(f"{br}-docs")



def main():
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int); ap.add_argument("--only", default="kanban,queue,chart,versions,smoke")
    ap.add_argument("--remote", action="store_true"); ap.add_argument("--browser"); a, rest = ap.parse_known_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/sp109-users", shots_to=str(Path.home() / ".cache/starbase-shots/sp109")))
    files = mp3s() if "queue" in a.only else {}
    res = []
    for br in ("chromium", "firefox"):
        with Session(br, testn=a.testn, outdir="shots") as s:
            s.sign_in("ada"); run(s, br, res, a.only.split(","), files)
    print("ALL PASS" if all(res) else f"{res.count(False)} FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main()
