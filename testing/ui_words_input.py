#!/usr/bin/env python3
"""Real-input check of card 93 (UI words): Kanban archive -> "Delete forever" (list button + confirm), the button works.
  ui_words_input.py --testn N [--browser chromium|firefox] [--shots DIR]   (NOT run by the builder)
Flow: new board, add a card, open it, Archive card, open Archive, screenshot, click kanban:delete:0,
screenshot the confirm dialog, click kanban:confirm-delete, expect the archive to be empty again."""
import argparse, os, sys, time
from pathlib import Path
from uuid import uuid4
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

def check(browser, testn, shots):
    with Session(browser, testn=testn) as s:
        s.sign_in(); s.open("drive")
        s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
        s.pg.keyboard.type(f"Words {uuid4().hex[:6]}"); s.click_text("kanban:create"); assert s.wait_text("kanban:add:0"); assert s.wait_text("kanban:add:0")
        s.click_text("kanban:add:0"); assert s.wait_text("kanban:card-title"); s.click_text("kanban:card-title"); s.pg.keyboard.type("Old card")
        s.click_text("kanban:apply-card"); assert s.wait_text("kanban:card:0:0")
        s.click_text("kanban:expand:0:0"); assert s.wait_text("kanban:archive-card")
        s.click_text("kanban:archive-card"); time.sleep(1)
        s.click_text("kanban:archive"); assert s.wait_text("kanban:delete:0"), "Archive list has no delete button"
        time.sleep(1); s.pg.screenshot(path=f"{shots}/{browser}-archive.png")
        s.click_text("kanban:delete:0"); assert s.wait_text("kanban:confirm-delete"), "no confirm dialog"
        time.sleep(1); s.pg.screenshot(path=f"{shots}/{browser}-confirm.png")
        s.click_text("kanban:confirm-delete"); time.sleep(1)
        assert s.wait_for(lambda: "kanban:delete:0" not in (s.snapshot().get("targets") or {}), 10), "card not deleted"
        print(f"PASS {browser}: archived a card, 'Delete forever' list button + confirm, card gone", flush=True)

if __name__ == "__main__":
    p = argparse.ArgumentParser(); p.add_argument("--testn", type=int, required=True)
    p.add_argument("--browser", choices=("chromium", "firefox")); p.add_argument("--remote", action="store_true"); p.add_argument("--shots")
    a = p.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-ui-words", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/wd93")))
    for b in (a.browser,) if a.browser else ("chromium", "firefox"):
        check(b, a.testn, a.shots or "shots")
