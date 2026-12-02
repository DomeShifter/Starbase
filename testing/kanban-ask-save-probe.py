#!/usr/bin/env python3
"""Probe (card 171): after an edit, the first Escape only leaves the field (window stays, no question);
the second asks "Save changes?", which must then stay: sample askSave + question every 100 ms for 2 s.
Cases: title edit, notes edit. Want ask=True q=True win=True in every sample.
Then the three answers, each after a notes edit: Save (window closes, the edit is saved), Keep editing
(Escape on the question: question goes, window and edit stay), Discard (window closes, nothing saved).
Every check prints PASS/FAIL; any FAIL (or missing data) exits 1.
Run: kanban-ask-save-probe.py --testn N [--browser chromium|firefox]"""
import argparse, importlib.util, os, sys, time
from pathlib import Path
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def main(br, testn):
    spec = importlib.util.spec_from_file_location("kcl", str(Path(__file__).with_name("kanban-card-layout-input.py")))
    kcl = importlib.util.module_from_spec(spec); spec.loader.exec_module(kcl)
    res = []
    rec = lambda n, ok, d="": (res.append(bool(ok)), print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True))
    with Session(br, testn=testn) as s:
        s.sign_in(); bid = kcl.board(s); s.pg.set_viewport_size({"width": 1280, "height": 800})
        tg = lambda: (s.snapshot() or {}).get("targets") or {}
        notes = lambda: s.pg.request.get(s.base + "/api/files/" + bid).json()["columns"][0]["cards"][0]["description"]
        def edit(field, word):
            s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
            s.click_text("kanban:expand:0:0"); rec(f"{field}: window opens", kcl.poll(lambda: "kanban:card-window" in tg(), 10))
            s.click_text(field); s.pg.keyboard.press("Control+End"); s.pg.keyboard.type(word); time.sleep(0.5)
            s.pg.keyboard.press("Escape"); time.sleep(0.7)
            a, w = s.snapshot("home.kanban.askSave"), "kanban:card-window" in tg()
            rec(f"{field}: first Escape keeps the window, no question", a is False and w, f"ask={a} win={w}")
            s.pg.keyboard.press("Escape")
            # The question is drawn the frame after askSave turns on: wait (max 1 s) for it, then sample 2 s.
            rec(f"{field}: second Escape asks Save changes?", kcl.poll(lambda: "kanban:ask-discard" in tg(), 1))
            line = []
            for i in range(20):
                t = tg(); line.append((s.snapshot("home.kanban.askSave") is True, "kanban:ask-discard" in t, "kanban:card-window" in t))
                time.sleep(0.1)
            rec(f"{field}: the question stays 2 s (20 samples)", all(all(x) for x in line), str(line[:2] + line[-2:]))
        for field in ("kanban:card-title", "kanban:card-description"):
            edit(field, " zz"); s.click_text("kanban:ask-discard"); kcl.poll(lambda: "kanban:card-window" not in tg(), 5)
        edit("kanban:card-description", " keepme")
        s.pg.keyboard.press("Escape"); time.sleep(0.8)
        t = tg()
        rec("Keep editing (Escape on the question): question gone, window stays", "kanban:ask-discard" not in t and "kanban:card-window" in t and s.snapshot("home.kanban.askSave") is False)
        rec("Keep editing: nothing saved yet", "keepme" not in notes())
        s.pg.keyboard.press("Escape"); rec("Keep editing: edit still pending (Escape asks again)", kcl.poll(lambda: "kanban:ask-save" in tg(), 5))
        s.click_text("kanban:ask-save")
        rec("Save: window closes", kcl.poll(lambda: "kanban:card-window" not in tg(), 5))
        rec("Save: the edit is saved", kcl.poll(lambda: notes().endswith("keepme"), 8), notes()[-20:])
        edit("kanban:card-description", " dropme"); s.click_text("kanban:ask-discard")
        rec("Discard: window closes", kcl.poll(lambda: "kanban:card-window" not in tg(), 5))
        time.sleep(1); rec("Discard: nothing saved", "dropme" not in notes() and notes().endswith("keepme"), notes()[-20:])
    return bool(res) and all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=21)
    ap.add_argument("--browser", choices=("chromium", "firefox"), default="chromium"); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kasp", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k171a"), extra={"kanban-card-layout-input.py": Path(__file__).with_name("kanban-card-layout-input.py").read_bytes()}))
    sys.exit(0 if main(a.browser, a.testn) else 1)
