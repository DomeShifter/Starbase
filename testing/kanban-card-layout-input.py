#!/usr/bin/env python3
# Last updated: 2026-12-01T15:50:00Z
"""Real-input check of the Kanban large card window (card 171 step A), Chromium and Firefox, light.
At 1280x800, 1920x1080, 1280x720 and 640x480, with a card holding 120 lines of notes:
 1. open the card (kanban:expand:0:0): the window (kanban:card-window) shows, centred, about 80% wide
    (at most 1000 px) and 85% high; at 640x480 it fills the whole browser window;
 2. "Save" (kanban:save-card) is at the bottom right and "Archive card" (kanban:archive-card) at the bottom left,
    both inside the window, also after wheel-scrolling over the right column;
 3. the notes box (kanban:card-description) is >= 140 px tall; at 1280x800 about 650x470; the right
    column (kanban:card-side) is right of the notes (under them at 640x480);
 4. wheel over the notes box scrolls the text inside it (the box stays put);
 5. click in the notes, type, press Escape: the window is STILL there; Escape again: "Save changes?" shows
    (kanban:ask-save); click Discard (kanban:ask-discard): the window closes and the card text is unchanged;
 6. reopen, click the dimmed board outside the window (no edits): the window closes, no question.
Run:  kanban-card-layout-input.py --testn N [--browser chromium|firefox] [--theme light|dark]
Shots (window open, untouched): <browser>-<theme>-<w>x<h>.png"""
import argparse, os, sys, time
from pathlib import Path
from uuid import uuid4
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

SIZES = [(1280, 800), (1920, 1080), (1280, 720), (960, 720), (640, 480)]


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


def check(br, testn, theme="light"):
    res = []
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True))
    with Session(br, testn=testn, theme=theme) as s:
        s.sign_in(); bid = board(s)
        def tg():  # label -> [left, top, width, height] from the hook's centres ("targets") and sizes ("target_sizes")
            st = s.snapshot() or {}; c, z = st.get("targets") or {}, st.get("target_sizes") or {}
            return {k: [c[k][0] - z[k][0] / 2, c[k][1] - z[k][1] / 2, z[k][0], z[k][1]] for k in c if k in z}
        win = "kanban:card-window"
        for w, h in SIZES:
            s.pg.set_viewport_size({"width": w, "height": h})
            s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
            s.click_text("kanban:expand:0:0")
            rec(f"{w}x{h} window opens", poll(lambda: win in tg(), 10))
            p = tg().get(win) or [0, 0, 0, 0]
            if w >= 700:
                ok = abs(p[2] - min(w * 0.8, 1000)) < 3 and abs(p[3] - h * 0.85) < 3 and abs(p[0] + p[2] / 2 - w / 2) < 3
            else:
                ok = p == [0, 0, w, h] or (abs(p[2] - w) < 2 and abs(p[3] - h) < 2)
            rec(f"{w}x{h} window size and place", ok, str(p))
            time.sleep(0.5); s.shot(f"{br}-{theme}-{w}x{h}")  # window open, untouched: the mockup comparison shot
            def inside():
                t = tg(); q = t.get(win)
                if not q: return False
                a, sv = t.get("kanban:archive-card"), t.get("kanban:save-card")
                if not a or not sv or sv[0] < a[0]: return False
                return all(r[0] >= q[0] and r[1] >= q[1] and r[0] + r[2] <= q[0] + q[2] + 1 and r[1] + r[3] <= min(h, q[1] + q[3]) + 1 for r in (a, sv))
            rec(f"{w}x{h} Archive left, Save right, inside the window", poll(inside, 10), str({k: tg().get(k) for k in (win, "kanban:save-card")}))
            d, side = tg().get("kanban:card-description") or [0, 0, 0, 0], tg().get("kanban:card-side") or [0, 0, 0, 0]
            rec(f"{w}x{h} notes >= 140 tall", d[3] >= 139, str(d))
            rec(f"{w}x{h} right column placed", side[0] > d[0] + d[2] if w >= 700 else side[1] > d[1], f"{side} vs {d}")
            lab, col = tg().get("kanban:card-label"), tg().get("kanban:move")
            # kanban:card-label is the text inside the Label box (13 px in from its frame), so compare centres and widths.
            rec(f"{w}x{h} Column drop-down is the house 36 px field, as wide as Label",
                bool(lab and col) and abs(col[3] - 36) < 2 and abs((col[0] + col[2] / 2) - (lab[0] + lab[2] / 2)) < 2 and 0 <= col[2] - lab[2] < 30, f"col {col} label {lab}")
            if (w, h) == (1280, 800):
                rec("1280x800 notes about 650x470", abs(d[2] - 650) < 30 and abs(d[3] - 470) < 40, str(d))
            s.pg.mouse.move(side[0] + side[2] / 2, side[1] + 20); s.pg.mouse.wheel(0, 600); time.sleep(0.5)
            rec(f"{w}x{h} bottom row still inside after wheel on the fields", inside())
            if (w, h) == (1280, 800):
                clip = {"x": d[0] + 2, "y": d[1] + 2, "width": d[2] - 4, "height": d[3] - 4}
                before = s.pg.screenshot(clip=clip)
                s.pg.mouse.move(d[0] + d[2] / 2, d[1] + d[3] / 2); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                rec("wheel over the notes leaves the box in place", tg()["kanban:card-description"][1] == d[1])
                rec("wheel over the notes scrolls the text (the box's pixels changed)", s.pg.screenshot(clip=clip) != before)
                s.click_text("kanban:card-description"); s.pg.keyboard.type(" teh ")
                typed = lambda: [m["word"] for m in (s.snapshot("home.kanban.spell.marks") or []) if m["field"] == "description"]
                rec("typing in the notes lands (the spell checker marks the typed 'teh')", poll(lambda: "teh" in typed(), 8), str(typed()))
                s.pg.keyboard.press("Escape"); time.sleep(0.7)
                rec("Escape in the notes keeps the window", win in tg())
                s.pg.keyboard.press("Escape")
                rec("second Escape asks Save changes?", poll(lambda: "kanban:ask-save" in tg(), 5))
                time.sleep(1)
                rec("Save changes? stays up until answered", s.snapshot("home.kanban.askSave") is True and "kanban:ask-discard" in tg(), str(s.snapshot("home.kanban.askSave")) + " " + str(tg().get("kanban:ask-discard")))
                s.click_text("kanban:ask-discard")
                rec("Discard closes the window", poll(lambda: win not in tg(), 5))
                saved = s.pg.request.get(s.base + "/api/files/" + bid).json()["columns"][0]["cards"][0]["description"]
                rec("typed text made the card dirty and Discard left the saved notes unchanged", saved.endswith("line 119") and "teh" not in saved, saved[-20:])
                s.click_text("kanban:expand:0:0"); poll(lambda: win in tg(), 10)
                s.pg.mouse.click(10, h - 10)
                rec("click on the dimmed board closes an unchanged card", poll(lambda: win not in tg(), 5))
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=21)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    ap.add_argument("--theme", choices=("light", "dark"), default="light")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kcl", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k171a")))
    ok = all([check(b, a.testn, a.theme) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
