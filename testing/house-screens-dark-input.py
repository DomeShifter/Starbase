#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Card 139 step 1 look-check, dark appearance. Shots only (read them), plus text checks where a target exists.
Dark switch: localStorage starbase_drive_dark=1, set BEFORE opening the screen, then reload (the Settings tabs part
never switched to dark in the first version because it was set after opening).
Screens: Drive (New menu, New folder dialog); Settings tabs (every tab: Folders with 12+ roots if seeded, Backups,
Photos, Appearance...); Notes note dialog; Kanban card panel; Sheets File > Settings; Photos (always dark).
Run: python3 testing/house-screens-dark-input.py --testn N   (Chromium + Firefox)"""
import sys, time
from pathlib import Path
sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

if "--remote" not in sys.argv:
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/house-dark", shots_to=str(Path.home() / ".cache/starbase-shots/sb139f-dark")))
testn = int(sys.argv[sys.argv.index("--testn") + 1])


def soft(label, fn):
    try:
        fn()
    except Exception as e:  # a missing target must not hide the other screens
        print("MISSING", label, str(e)[:200], flush=True)


for br in ("chromium", "firefox"):
    with Session(br, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        s.open("drive")
        s.pg.evaluate("localStorage.setItem('starbase_drive_dark','1')")
        s.pg.reload(); s.open("drive"); time.sleep(2)
        tg = lambda: s.snapshot("targets") or {}
        s.shot(f"{br}-drive-dark")
        s.click_text("New"); time.sleep(1); s.shot(f"{br}-new-menu-dark")
        soft("New folder", lambda: (s.click_text("New folder"), time.sleep(1), s.shot(f"{br}-new-folder-dark")))
        s.key("Escape"); time.sleep(0.5)
        # Settings tabs, in dark from the start
        s.click_text("account:avatar", button=3)
        s.wait_for(lambda: tg().get("appearance:now"), secs=8)
        for tab in ("Folders", "Backups", "Photos", "Appearance", "Account"):
            soft(f"tab {tab}", lambda tab=tab: (s.click_text(f"tab:{tab}"), time.sleep(1), s.shot(f"{br}-settings-{tab.lower()}-dark")))
        print(br, "dark flag in Settings snapshot:", (s.snapshot("account") or {}).get("dark"), flush=True)
        s.key("Escape"); time.sleep(0.5)
        # Notes: note dialog (workspace switch > Notes, add a note, open it)
        def notes():
            s.click_text("workspace:switch"); s.click_text("workspace:notes"); time.sleep(2)
            s.click_text("notes:new-text"); s.pg.keyboard.type("Dark check"); s.click_text("notes:add"); time.sleep(1.5)
            s.click_text("notes:card:1"); time.sleep(1); s.shot(f"{br}-notes-dialog-dark")
            s.key("Escape")
        soft("notes", notes)
        # Kanban: new board, open a card (panel)
        def kanban():
            s.open("drive")
            s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
            s.pg.keyboard.type("Dark board"); s.click_text("kanban:create"); time.sleep(3)
            pages = s.pg.context.pages
            if len(pages) > 1:
                s.pg = pages[-1]; s.pg.bring_to_front(); s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(3)
            s.shot(f"{br}-kanban-board-dark")
            card = next((k for k in tg() if k.startswith("kanban:card:")), None)
            if card:
                s.click_text(card); time.sleep(1); s.shot(f"{br}-kanban-card-panel-dark")
        soft("kanban", kanban)
        # Sheets: File > Settings
        def sheets():
            s.open("sheets"); time.sleep(2)
            s.click_text("File"); time.sleep(0.8)
            s.click_text("Settings"); time.sleep(1); s.shot(f"{br}-sheets-file-settings-dark")
            s.key("Escape")
        soft("sheets", sheets)
        # Photos (always dark)
        s.open("drive")
        s.hook("home:photos", on=True); time.sleep(4); s.shot(f"{br}-photos")
print("DONE")
