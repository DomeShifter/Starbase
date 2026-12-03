#!/usr/bin/env python3
# Last updated: 2026-12-03
"""Real input for card 212: backups cope with files deleted outside Starbase, Chromium and Firefox.
Seed (BEFORE starting the test server; plain file writes, no API, never James's real settings):
  python3 testing/card212-backups-deleted-outside-input.py --seed <server base folder> <throwaway empty backup folder>
  It writes <base>/.starsheets-backup.json = {"enabled": true, "on": false, "to": <folder>, "key": <new key>, "dev": <its disk>}.
  The backup folder must be on the same machine as the server and the script (it deletes files in it for steps 4-5).
  Server in a container: add `--to <the same folder as the server sees it>` (e.g. a folder under its /cache mount);
  the folder must not be inside the files being backed up. Run the script on that machine (BOX=ct105).
Run:  python3 testing/card212-backups-deleted-outside-input.py http://<host>:<port> --browser chromium|firefox --backups <folder> [--shots DIR]
Checks (clicks are real, through house targets; state from the test hook account.backupList):
 1. Empty folder + "Back up now": a new set is started by itself (same disk), one backup listed; again: two.
 2. Delete on the newest: the confirm row opens (deleteAsk), says how much it frees (frees set), Cancel closes it, both stay.
 3. Delete + Delete: the backup is gone at once (count 1), no error. The grey note under the list is there.
 4. Delete the pack files in <folder>/data by hand, "Back up now": the old backup is marked damaged
    (damaged == 1, label target settings:backups:damaged:<short>, the line above the list), the new one is not.
 5. Delete <folder>/config by hand, reopen the tab: folderDamaged, "Start new backups here", confirm: list empty, no error.
 Smoke: click into, type in and wheel-scroll the Backups tab. Dark shots."""
import sys, os, time, json, secrets, shutil
args = sys.argv[1:]
if args and args[0] == "--seed":
    base, folder = args[1], args[2]
    os.makedirs(folder, exist_ok=True)
    assert not os.listdir(folder), "the backup folder must be empty (throwaway)"
    key = "-".join(secrets.token_hex(2) for _ in range(8))
    with open(os.path.join(base, ".starsheets-backup.json"), "w") as f:
        json.dump({"enabled": True, "on": False, "hour": 3, "to": args[args.index("--to") + 1] if "--to" in args else folder, "key": key, "dev": os.stat(folder).st_dev}, f)
    print("seeded", folder)
    sys.exit(0)
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/c212-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
folder = args[args.index("--backups") + 1]
fails = []
# The Backups tab scrolls inside the dialog; its rows can sit under the footer buttons. Clicks inside this box only
# (the visible part of the tab, measured at 1280x800: below the tabs, above Close/Back up now/Save).
BODY = (345, 180, 935, 640)
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)

with U.Session(br, base=base, outdir="shots", theme="dark") as s:
    s.sign_in("ada"); s.open("drive"); time.sleep(2)
    acc = lambda: s.snapshot().get("account") or {}
    bl = lambda: acc().get("backupList") or {}
    err = lambda: (acc().get("backupNote") or {}).get("error")
    shorts = lambda: sorted(k.split(":")[-1] for k in (s.snapshot().get("targets") or {}) if k.startswith("settings:backups:delete:"))
    s.hook("account:backups"); time.sleep(2)
    # Smoke: click into the folder box, type, and prove the typed text was drawn (pixels of the box change,
    # and go back when it is deleted again: the saved folder is never changed).
    tg = lambda k: (s.snapshot().get("targets") or {}).get(k)
    fx = tg("/backups")
    check("smoke: the folder box is there", bool(fx), fx)
    box = lambda: s.pg.screenshot(clip={"x": fx[0] - 150, "y": fx[1] - 10, "width": 300, "height": 20}) if fx else b""
    before = box(); s.click_text("/backups", clip=BODY); s.pg.keyboard.press("End"); s.pg.keyboard.type("zz", delay=30); time.sleep(0.6)
    typed = box(); s.pg.keyboard.press("Backspace"); s.pg.keyboard.press("Backspace"); time.sleep(0.6)
    check("smoke: typed text shows in the box", bool(fx) and typed != before)
    s.pg.mouse.click(fx[0] + 300 if fx else 640, 600); time.sleep(0.3)
    # 1
    s.click_text("Back up now")
    check("1 empty folder: a new set starts, one backup", s.wait_for(lambda: bl().get("count") == 1, secs=90), bl())
    check("1 README written", os.path.isfile(os.path.join(folder, "README.txt")))
    time.sleep(3); s.click_text("Back up now")
    check("1 second backup listed", s.wait_for(lambda: bl().get("count") == 2, secs=90), bl())
    s.shot("c212-two")
    # Smoke: the wheel scrolls the tab (two rows now reach under the fold).
    y0 = (tg("settings:backups-enabled") or [0, 0])[1]
    s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, 300); time.sleep(0.6)
    y1 = (tg("settings:backups-enabled") or [0, y0])[1]
    check("smoke: the wheel scrolled the tab", y0 > 0 and y1 < y0, (y0, y1))
    s.pg.mouse.wheel(0, -300); time.sleep(0.4)
    # 2
    rows = shorts()
    check("2 every row has a Delete target", len(rows) == 2, rows)
    newest = rows[0] if rows else ""  # any one of the two (short ids sort by hash, not by time)
    s.click_text(f"settings:backups:delete:{newest}", clip=BODY)
    check("2 Delete asks first", s.wait_for(lambda: bl().get("deleteAsk") == newest, secs=10), bl())
    check("2 the question says how much it frees", s.wait_for(lambda: bool(bl().get("frees")), secs=20), bl())
    s.shot("c212-delete-ask")
    s.click_text(f"settings:backups:delete-ask:{newest}:cancel", clip=BODY)
    check("2 Cancel keeps both", s.wait_for(lambda: bl().get("deleteAsk") is None and bl().get("count") == 2, secs=10), bl())
    # 3
    s.click_text(f"settings:backups:delete:{newest}", clip=BODY); s.wait_for(lambda: bl().get("deleteAsk") == newest, secs=10)
    s.click_text(f"settings:backups:delete-ask:{newest}:confirm", clip=BODY)
    check("3 Delete removes it at once", s.wait_for(lambda: bl().get("count") == 1, secs=60), bl())
    check("3 no error", not err(), err())
    check("3 the note under the list", "settings:backups:note" in (s.snapshot().get("targets") or {}))
    # 4
    scroll = lambda: [(s.pg.mouse.move(640, 450), s.pg.mouse.wheel(0, 400), time.sleep(0.4)) for _ in range(6)]  # rows sit under the fold
    scroll(); old = shorts()
    check("4 the backup left before the damage is listed", len(old) == 1, old)
    shutil.rmtree(os.path.join(folder, "data")); os.makedirs(os.path.join(folder, "data"))
    s.click_text("Back up now")
    check("4 the next backup lists two", s.wait_for(lambda: bl().get("count") == 2, secs=90), bl())
    check("4 one backup marked damaged", s.wait_for(lambda: bl().get("damaged") == 1, secs=20), bl())
    check("4 no error line (Whose files still loads)", not err(), err())
    scroll()
    t = s.snapshot().get("targets") or {}
    # The repair gives the damaged backup a new id (rustic's repair_snapshots), so find it by its place: the list is
    # newest first, so the backup left from before the damage is the lower row, and only it carries the label.
    dmg = [k.split(":")[-1] for k in t if k.startswith("settings:backups:damaged:")]
    rows = sorted((t[k][1], k.split(":")[-1]) for k in t if k.startswith("settings:backups:delete:"))
    check("4 the old one carries the label", len(dmg) == 1 and len(rows) == 2 and rows[-1][1] == dmg[0]
          and abs(t[f"settings:backups:damaged:{dmg[0]}"][1] - rows[-1][0]) < 12, (dmg, rows))
    check("4 the line over the list", "settings:backups:damaged-line" in t)
    s.shot("c212-damaged")
    # 5
    os.remove(os.path.join(folder, "config"))
    s.hook("account:backups"); time.sleep(3)
    check("5 the folder is called damaged, with a way out", s.wait_for(lambda: bl().get("folderDamaged") is True, secs=20), bl())
    s.click_text("settings:backups:fresh", clip=BODY)
    check("5 it asks first", s.wait_for(lambda: bl().get("freshAsk") is True, secs=10), bl())
    s.shot("c212-fresh-ask")
    s.click_text("settings:backups:fresh-ask:confirm", clip=BODY)
    check("5 new backups started: list empty, no error", s.wait_for(lambda: bl().get("shown") == "none" and not err(), secs=30), (bl(), err()))
    body = s.pg.evaluate("() => document.body.innerText || ''").lower()
    check("no rustic words in the page text", "rustic" not in body, body[:200])
print("ALL PASS" if not fails else f"FAILED: {fails}")
sys.exit(1 if fails else 0)
