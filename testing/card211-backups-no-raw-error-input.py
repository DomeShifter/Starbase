#!/usr/bin/env python3
# Last updated: 2026-12-03
"""Real input for card 211: Settings > Backups never shows rustic's raw error, Chromium and Firefox.
Run:  python3 testing/card211-backups-no-raw-error-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Test server setup (same as prod on 2026-12-03), BEFORE starting the server: an EMPTY folder (e.g. <base>/empty-backups,
no files in it) and <base>/.starsheets-backup.json = {"enabled": false, "on": true, "hour": 3, "to": "<that folder>",
"key": "x"} (do not POST /api/backup with a new folder: that would make a backup store in it).
Checks (clicks are real, through house targets):
 1. Backups off: the Backups tab shows "Backups off", lists nothing (test hook account.backupList.shown == "off"),
    shows no error (account.backupNote.error empty). (The list IS asked for, quietly: its failure is never shown.)
 2. Click the switch on: the list says "There are no backups in <folder> yet." (shown == "none"), still no error,
    and no text on screen mentions rustic.
 3. Click "Back up now": one backup appears in the list (shown == "list", count 1).
 4. Click the switch off again: the backup stays listed with "Existing backups can still be restored."
    (shown == "off-list", count 1), no error.
 Smoke: click into, type in and wheel-scroll the Backups tab. Dark shots."""
import sys, os, time
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/c211-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)

with U.Session(br, base=base, outdir="shots", theme="dark") as s:
    s.sign_in("ada"); s.open("drive"); time.sleep(2)
    acc = lambda: s.snapshot().get("account") or {}
    shown = lambda: (acc().get("backupList") or {}).get("shown")
    err = lambda: (acc().get("backupNote") or {}).get("error")
    s.hook("account:backups"); time.sleep(2)
    check("off: list shows the off state", s.wait_for(lambda: shown() == "off", secs=10), acc().get("backupList"))
    check("off: no error shown", not err(), err())
    s.shot("c211-off")
    # smoke: wheel-scroll, click and type inside the tab
    s.pg.mouse.move(640, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.5); s.pg.mouse.wheel(0, -300)
    s.pg.mouse.click(640, 400); s.pg.keyboard.type("x", delay=30); time.sleep(0.5)
    s.click_text("settings:backups-enabled")
    check("on: empty folder says there are no backups", s.wait_for(lambda: shown() == "none", secs=15), acc().get("backupList"))
    check("on: no error shown", not err(), err())
    body = s.pg.evaluate("() => document.body.innerText || ''").lower()
    check("on: no rustic words in the page text", "rustic" not in body and "backtrace" not in body, body[:200])
    s.shot("c211-on-empty")
    s.click_text("Back up now")
    count = lambda: (acc().get("backupList") or {}).get("count")
    check("on: Back up now lists one backup", s.wait_for(lambda: shown() == "list" and count() == 1, secs=60), acc().get("backupList"))
    s.click_text("settings:backups-enabled")
    check("off again: the backup stays listed for restore", s.wait_for(lambda: shown() == "off-list" and count() == 1, secs=10), acc().get("backupList"))
    check("off again: no error", not err(), err())
    s.shot("c211-off-with-backup")
print("ALL PASS" if not fails else f"FAILED: {fails}")
sys.exit(1 if fails else 0)
