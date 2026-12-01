#!/usr/bin/env python3
"""Probe (card 171): after an edit, the first Escape only leaves the field (window stays, no question);
the second asks "Save changes?", which must then stay: sample askSave + question every 100 ms for 2 s.
Cases: title edit, notes edit. Want ask=True q=True win=True in every sample.
Run: kanban-ask-save-probe.py --testn N [--browser chromium|firefox]"""
import argparse, importlib.util, os, sys, time
from pathlib import Path
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def main(br, testn):
    spec = importlib.util.spec_from_file_location("kcl", str(Path(__file__).with_name("kanban-card-layout-input.py")))
    kcl = importlib.util.module_from_spec(spec); spec.loader.exec_module(kcl)
    with Session(br, testn=testn) as s:
        s.sign_in(); bid = kcl.board(s); s.pg.set_viewport_size({"width": 1280, "height": 800})
        for field in ("kanban:card-title", "kanban:card-description"):
            s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
            s.click_text("kanban:expand:0:0"); time.sleep(1)
            s.click_text(field); s.pg.keyboard.type(" zz"); time.sleep(0.5)
            s.pg.keyboard.press("Escape"); time.sleep(0.7)
            t = (s.snapshot() or {}).get("targets") or {}
            print(br, field, "after first Escape (want ask=False win=True):",
                  f"ask={s.snapshot('home.kanban.askSave')} win={'kanban:card-window' in t}", flush=True)
            s.pg.keyboard.press("Escape")
            line = []
            for i in range(20):
                st = s.snapshot() or {}; t = st.get("targets") or {}
                line.append(f"{i*100}ms ask={s.snapshot('home.kanban.askSave')} q={'kanban:ask-discard' in t} win={'kanban:card-window' in t}")
                time.sleep(0.1)
            print(br, field, " | ".join(line[:4] + line[-2:]), flush=True)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=21)
    ap.add_argument("--browser", choices=("chromium", "firefox"), default="chromium"); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kasp", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/k171a"), extra={"kanban-card-layout-input.py": Path(__file__).with_name("kanban-card-layout-input.py").read_bytes()}))
    main(a.browser, a.testn)
