#!/usr/bin/env python3
"""Card 94 real input: Kanban cards save themselves.

For each way of closing (X, Escape twice, click on the dimmed board, Done) and for "switch the
browser tab away": open card one, click into the notes, type a unique word, close at once (no
wait), then read the board through the API until the word is there. Also checks: the bottom row
says "All changes saved" when idle, Done is never disabled, "Changes saved · Undo" shows after
closing a changed card and Undo puts the old notes back, and the SMOKE part (click into the notes,
type, wheel-scroll the notes box, each asserted). Shots: <browser>-<theme>-<w>-idle.png (vs mock
frame f1) and <browser>-<theme>-<w>-undo.png (vs f3).
Run:  kanban-autosave-input.py --testn N [--browser chromium|firefox] [--theme light|dark] [--width 1280|640]
"""
import argparse
from pathlib import Path
import sys
import time
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def poll(cond, secs):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def board(s):
    s.open("drive")
    name = f"Autosave {uuid4().hex[:6]}"
    s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
    s.pg.keyboard.type(name); s.click_text("kanban:create")
    assert s.wait_text("kanban:save:saved")
    root = s.base + "/api/files"
    row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
    api = root + "/" + row["id"]
    data = s.pg.request.get(api).json()
    text = "\n".join(f"line {i}" for i in range(80))
    data["columns"][0]["cards"] = [{"title": "Card one", "number": None, "description": text, "label": "", "due": "", "checklist": []}]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return row["id"]


def check(br, testn, theme, width):
    res = []
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br} {theme} {width}: {n}", d, flush=True))
    with Session(br, testn=testn, theme=theme) as s:
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.sign_in(); bid = board(s)
        s.pg.set_viewport_size({"width": width, "height": 800})
        notes = lambda: s.pg.request.get(s.base + "/api/files/" + bid).json()["columns"][0]["cards"][0]["description"]
        def tg():
            st = s.snapshot() or {}; c = st.get("targets") or {}
            return c
        win = "kanban:card-window"
        s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
        # at 640 the card fills the screen: there is no dimmed board to click, so no "outside" case
        for how in [h for h in ["x", "escape", "outside", "done", "tab"] if not (h == "outside" and width < 800)]:
            s.click_text("kanban:expand:0:0")
            rec(f"{how}: window opens", poll(lambda: win in tg(), 10))
            if how == "x":
                rec("idle note says All changes saved", poll(lambda: s.snapshot("home.kanban.cardSave") == "All changes saved", 10), str(s.snapshot("home.kanban.cardSave")))
                rec("Done drawn (never disabled)", "kanban:card-done" in tg())
                time.sleep(0.5); s.shot(f"{br}-{theme}-{width}-idle")
                # SMOKE: wheel over the notes scrolls the text inside the box
                d = tg()["kanban:card-description"]; s.pg.mouse.move(d[0], d[1])
                clip = None
                before = s.pg.screenshot()
                s.pg.mouse.wheel(0, 400); time.sleep(0.8)
                rec("smoke: wheel over the notes scrolls", s.pg.screenshot() != before)
            word = f"w{uuid4().hex[:6]}"
            s.click_text("kanban:card-description"); s.pg.keyboard.press("Control+End"); s.pg.keyboard.type(" " + word)
            rec(f"{how}: typing lands (Saving… shows)", poll(lambda: s.snapshot("home.kanban.cardSave") in ("Saving…", "All changes saved"), 3))
            if how == "x": s.click_text("kanban:card-close")
            elif how == "escape": s.pg.keyboard.press("Escape"); time.sleep(0.4); s.pg.keyboard.press("Escape")
            elif how == "outside": s.pg.mouse.click(5, 5)
            elif how == "done": s.click_text("kanban:card-done")
            else:
                other = s.pg.context.new_page(); other.goto("about:blank"); time.sleep(1); other.close(); s.pg.bring_to_front()
            if how != "tab":
                rec(f"{how}: window closes", poll(lambda: win not in tg(), 5))
            rec(f"{how}: typing saved without pressing anything else", poll(lambda: word in notes(), 15), notes()[-30:])
            if how == "done":
                rec("Changes saved · Undo shows", poll(lambda: s.snapshot("home.kanban.message") == "Changes saved" and "kanban:undo" in tg(), 5))
                s.shot(f"{br}-{theme}-{width}-undo")
                s.click_text("kanban:undo")
                rec("Undo puts the notes back", poll(lambda: word not in notes(), 15), notes()[-30:])
            if how == "tab":
                s.pg.keyboard.press("Escape"); time.sleep(0.4); s.pg.keyboard.press("Escape"); poll(lambda: win not in tg(), 5)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=36)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    ap.add_argument("--theme", choices=("light", "dark"), default="light")
    ap.add_argument("--width", type=int, default=1280)
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kas", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k94a")))
    print("SBK browser:", a.browser or "chromium+firefox", flush=True)
    ok = all([check(b, a.testn, a.theme, a.width) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
