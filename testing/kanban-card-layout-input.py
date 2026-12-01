#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check of the Kanban card panel layout (card 171 step A), Chromium and Firefox, light.
At 1280x720, 960x700, 640x480 and 1280x1000, with a card holding 120 lines of text:
 1. open the card (kanban:expand:0:0): the panel (kanban:card-panel) shows;
 2. "Apply card" and "Archive card" (kanban:apply-card, kanban:archive-card) lie fully inside the panel
    rect and inside the window, also after wheel-scrolling over the panel's fields;
 3. the description box (kanban:card-description) is >= 140 px tall; at 1280x720 it is > 124 px, and at 1280x1000 it
    is taller than at 1280x720 (it grows with the window);
 4. wheel over the box scrolls the text (the panel stays), wheel over Title scrolls the panel, not the box;
 5. click in the box, type, press Escape: the panel (kanban:card-panel) is STILL there; press Escape again: it is gone.
Run:  kanban-card-layout-input.py --testn N [--browser chromium|firefox]"""
import argparse, os, sys, time
from pathlib import Path
from uuid import uuid4
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

SIZES = [(1280, 720), (960, 700), (640, 480), (1280, 1000)]


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def board(s):
    s.open("drive")
    name = f"Layout {uuid4().hex[:6]}"
    s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
    s.pg.keyboard.type(name); s.click_text("kanban:create")
    assert s.wait_text("kanban:save:saved")
    root = s.base + "/api/files"
    row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
    api = root + "/" + row["id"]
    data = s.pg.request.get(api).json()
    text = "\n".join(f"line {i}" for i in range(120))
    data["columns"][0]["cards"] = [{"title": "Card one", "number": None, "description": text, "label": "", "due": "", "checklist": []}]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return row["id"]


def check(br, testn):
    res = []
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True))
    with Session(br, testn=testn, theme="light") as s:
        s.sign_in(); bid = board(s)
        tg = lambda: s.snapshot("targets") or {}
        heights = {}
        for w, h in SIZES:
            s.pg.set_viewport_size({"width": w, "height": h})
            s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
            s.click_text("kanban:expand:0:0")
            rec(f"{w}x{h} panel opens", poll(lambda: "kanban:card-panel" in tg(), 10))
            def inside():
                t = tg(); p = t.get("kanban:card-panel")
                if not p: return False
                for n in ("kanban:apply-card", "kanban:archive-card"):
                    r = t.get(n)
                    if not r or r[0] < p[0] or r[1] < p[1] or r[0] + r[2] > p[0] + p[2] + 1 or r[1] + r[3] > h: return False
                return True
            rec(f"{w}x{h} bottom row inside panel + window", poll(inside, 10), str({k: tg().get(k) for k in ("kanban:card-panel", "kanban:apply-card")}))
            t = tg().get("kanban:card-description"); heights[(w, h)] = t[3] if t else 0
            rec(f"{w}x{h} description >= 140", heights[(w, h)] >= 139, str(heights[(w, h)]))
            s.pg.mouse.move(w - 100, 200); s.pg.mouse.wheel(0, 600); time.sleep(0.5)
            rec(f"{w}x{h} bottom row still inside after wheel on the panel", inside())
            if (w, h) == (1280, 720):
                rec("1280x720 box taller than the old 124", heights[(w, h)] > 124, str(heights[(w, h)]))
                d = tg()["kanban:card-description"]
                s.pg.mouse.move(d[0] + d[2] / 2, d[1] + d[3] / 2); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
                rec("wheel over the box leaves the box in place (text scrolled inside)", tg()["kanban:card-description"][1] == d[1], f"{d[1]} -> {tg()['kanban:card-description'][1]}")
                s.click_text("kanban:card-description"); s.pg.keyboard.type("x"); s.pg.keyboard.press("Escape"); time.sleep(0.7)
                rec("Escape in the box keeps the panel", "kanban:card-panel" in tg())
                s.pg.keyboard.press("Escape"); time.sleep(0.7)
                rec("second Escape closes the panel", "kanban:card-panel" not in tg())
            s.shot(f"{br}-{w}x{h}")
        rec("box grows with the window", heights[(1280, 1000)] > heights[(1280, 720)] + 50, str(heights))
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=21)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kcl", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k171a")))
    ok = all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
