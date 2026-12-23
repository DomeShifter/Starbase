#!/usr/bin/env python3
"""Card 510: Settings > Backups has one Save (the window's), readable questions and honest errors.
Real input, plain http, Chromium and Firefox (one per run). Only throwaway folders in this test server's own cache.
1 before the first set-up: one Save, no Close, no "Back up now"; Cancel puts a typed folder back, Save closes with a word
  and sets nothing up; only "Set up backups" does.
2 "Back up now" makes a backup. Smoke: click into the folder box, type, wheel-scroll.
3 a changed folder waits on the other tabs too and "Back up now" sends nothing meanwhile; Cancel puts it back.
4 "Back up every day" switched, Save pressed on the Photos tab: kept, and the window closes.
5 the same from Sheets' own tab: the window comes back on Backups for the answer.
6 a save that fails says so and keeps what was typed. One the server did and answers late: "Saving", a second Save sends
  nothing, a choice made in Sheets meanwhile keeps the window open. "Back up now" without an answer "may still be running".
7 settings that never arrive: the error instead of "Loading", Try again brings them.
8 the delete question (pictures light and dark), Cancel, then delete one; restore into a new folder.
9 the backup folder damaged on the disk: the error without "Loading"; put right, the list is back.
Run: starbase-browser-kit run JOB testing/card510-backups-one-save-input.py [firefox]"""
import json
import os
import secrets
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
DAMAGED = "The backup folder is damaged"


def cache(base):
    """This test server's cache folder on the build box (the server calls it /cache)."""
    testn = int(base.rstrip("/").rsplit(":", 1)[1]) - 3100
    return Path(f"/srv/build/testdata/sstest{testn}/cache")


def run(browser, base):
    wrong = []

    def ok(what, good, seen=""):
        print(("PASS " if good else "FAIL ") + what + ("" if good else f" ({str(seen)[:300]})"), flush=True)
        if not good:
            wrong.append(what)

    with Session(browser, base=base, theme="light") as s:
        api = s.ctx.request
        sent = []
        tag = secrets.token_hex(3)
        one, two = f"/cache/c510-{tag}-a", f"/cache/c510-{tag}-b"
        disk = cache(base or os.environ["SBK_BASE"])
        account = lambda: s.snapshot().get("account") or {}  # noqa: E731
        targets = lambda: s.snapshot().get("targets") or {}  # noqa: E731
        kept = lambda: account().get("backupList") or {}  # noqa: E731
        note = lambda: account().get("backupNote") or {}  # noqa: E731
        waiting = lambda: (account().get("settingsDialog") or {}).get("waiting") or []  # noqa: E731
        window = lambda: "settings:save" in targets()  # noqa: E731
        toast = lambda: (account().get("settingsSync") or {}).get("toast") or ""  # noqa: E731
        saves = lambda: [json.loads(b) for m, p, b in sent if m == "POST" and p == "/api/backup"]  # noqa: E731
        runs = lambda: sum(1 for m, p, _ in sent if p == "/api/backup/run")  # noqa: E731

        def server():
            r = api.get(s.base + "/api/backup")
            if r.status != 200:
                raise RuntimeError(f"api/backup: {r.status}")
            return r.json()

        def body_box():
            """Where the tab's own content shows: under the tabs, above the window's buttons."""
            t = targets()
            x, y = t["settings:save"]
            top = t["settings:tab:Backups"][1]
            return (x - 460, top + 24, x + 60, y - 40)

        def click(name):
            s.click_text(name, clip=body_box())

        def reopen():
            if window():
                s.click_text("settings:cancel")
                s.need(s.wait_for(lambda: not window(), secs=10), "the window is closed")
            s.hook("account:backups")
            s.need(s.wait_for(lambda: window() and "/backups" in targets(), secs=30), "Settings > Backups is open")
            time.sleep(1)

        def type_folder(path):
            click("/backups")
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(path, delay=25)
            time.sleep(0.6)

        def idle(n):
            """Waits until no backup runs and at least n are listed."""
            return s.wait_for(lambda: not server()["running"] and kept().get("count", 0) >= n, secs=120)

        def shot(name):
            s.pg.mouse.move(5, 795)
            time.sleep(1)
            s.shot(f"{browser}-{name}")

        with s.setup():
            s.sign_in("ada")
            r = api.post(s.base + "/api/me/settings", data={"changes": {"scheme": {"v": "light"}}})
            s.need(r.status == 200, "the light look is saved to the account", r.text()[:200])
            # The other browser may have been here: this throwaway server's own backup settings go.
            (disk.parent / "data/.starsheets-backup.json").unlink(missing_ok=True)
            s.need(not server()["set_up"], "backups are not set up on this server yet", server())
            s.need(disk.is_dir(), "the server's cache is on this box", disk)
            s.pg.on("request", lambda q: "/api/backup" in q.url and sent.append((q.method, "/" + q.url.split("/", 3)[3], q.post_data)))
            s.open("drive")

        # 1
        reopen()
        t = targets()
        ok("1 no buttons of the tab's own", "Close" not in t and "Set up backups" in t and "Save" not in (s.snapshot().get("label_clashes") or {}), list(t))
        ok("1 nothing to back up to yet", "Back up now" not in t)
        shot("1-not-set-up")
        type_folder(one)
        ok("1 the typed folder waits for Save", "backups" in waiting(), waiting())
        reopen()
        ok("1 Cancel sent nothing and put it back", saves() == [] and "backups" not in waiting(), (saves(), waiting()))
        type_folder(one)
        s.click_text("settings:save")
        ok("1 Save closes with a word about it", s.wait_for(lambda: not window() and "not set up" in toast(), secs=10), toast())
        shot("1-save-not-kept")
        time.sleep(2)
        ok("1 and sets nothing up", saves() == [] and not server()["set_up"], (saves(), server()))
        reopen()
        type_folder(one)
        click("Set up backups")
        ok("1 the button sets it up", s.wait_for(lambda: (note().get("done") or "").startswith("Backups are set up"), secs=60), note())
        ok("1 it sent the folder", len(saves()) == 1 and saves()[0]["to"] == one, saves())
        ok("1 the window stays, to show the recovery key", window())
        shot("1-set-up")

        # 2 (a first backup may start by itself within a minute: wait for quiet)
        time.sleep(3)
        s.need(s.wait_for(lambda: not server()["running"], secs=120), "no backup runs")
        before = kept().get("count", 0)
        click("Back up now")
        ok("2 Back up now was sent", s.wait_for(lambda: runs() == 1, secs=10), sent[-3:])
        ok("2 and made a backup", idle(before + 1), (server(), kept()))
        shot("2-top")
        y0 = targets()["settings:backups-enabled"][1]
        x0, top, x1, bottom = body_box()
        s.pg.mouse.move((x0 + x1) / 2, (top + bottom) / 2)
        s.pg.mouse.wheel(0, 200)
        time.sleep(0.6)
        ok("2 the wheel scrolls the tab", targets()["settings:backups-enabled"][1] < y0)
        s.pg.mouse.wheel(0, -900)
        time.sleep(0.6)

        # 3
        n, r = len(saves()), runs()
        type_folder(two)
        shot("3-changed")
        ok("3 it says to save first", "settings:backups:save-first" in targets())
        click("Back up now")
        time.sleep(2)
        ok("3 Back up now sent nothing", runs() == r)
        s.click_text("settings:tab:Photos")
        ok("3 it still waits on another tab", "backups" in waiting(), waiting())
        s.click_text("settings:tab:Backups")
        ok("3 and is still there", "backups" in waiting() and "settings:backups:save-first" in targets(), waiting())
        reopen()
        ok("3 Cancel put it back", len(saves()) == n and waiting() == [] and server()["to"] == one, (waiting(), server()["to"]))

        # 4
        was = server()["on"]
        click("settings:backup-daily")
        s.need(s.wait_for(lambda: "backups" in waiting(), secs=5), "the switch waits for Save", waiting())
        s.click_text("settings:tab:Photos")
        s.click_text("settings:save")
        ok("4 Save on another tab keeps it", s.wait_for(lambda: server()["on"] != was, secs=20), server())
        ok("4 and the window closes", s.wait_for(lambda: not window(), secs=20))

        # 5
        s.open("sheets")
        reopen()
        click("settings:backup-daily")
        s.need(s.wait_for(lambda: "backups" in waiting(), secs=5), "the switch waits for Save (Sheets)", waiting())
        s.click_text("settings:tab:This spreadsheet")
        time.sleep(1)
        s.click_text("settings:save")
        ok("5 Save on Sheets' own tab keeps it", s.wait_for(lambda: server()["on"] == was, secs=20), server())
        s.open("drive")

        # 6
        reopen()
        s.ctx.route("**/api/backup", lambda q: q.abort() if q.request.method == "POST" else q.continue_())
        type_folder(two)
        s.click_text("settings:save")
        ok("6 a save that failed says so", s.wait_for(lambda: note().get("error"), secs=30), note())
        ok("6 and keeps what was typed", "backups" in waiting() and server()["to"] == one, (waiting(), server()["to"]))
        shot("6-failed")
        s.ctx.unroute("**/api/backup")
        # The server does it at once; its answer comes when `late` is let go.
        late = []
        s.ctx.route("**/api/backup", lambda q: late.append((q, q.fetch())) if q.request.method == "POST" else q.continue_())
        n = len(saves())
        s.click_text("settings:save")
        s.need(s.wait_for(lambda: late and server()["to"] == two, secs=60), "the server has the new folder, its answer is held", server())
        ok("6 the window waits", window() and "backups" in waiting(), waiting())
        shot("6-saving")
        s.click_text("settings:save")
        time.sleep(2)
        ok("6 a second Save sends nothing", len(saves()) == n + 1 and len(late) == 1, saves())
        late[0][0].fulfill(response=late[0][1])
        ok("6 the late answer is taken", s.wait_for(lambda: (note().get("done") or "").startswith("Backups are set up"), secs=20), note())
        ok("6 nothing waits any more", s.wait_for(lambda: waiting() == [], secs=10), waiting())
        ok("6 and nobody else is blamed", "another device" not in toast(), toast())
        s.ctx.unroute("**/api/backup")
        type_folder(one)
        s.click_text("settings:save")
        ok("6 back to the first folder: its backups are found", s.wait_for(lambda: (note().get("done") or "").startswith("Found the backups"), secs=60), note())
        ok("6 and listed", idle(1), kept())
        held = []
        s.ctx.route("**/api/backup/run", lambda q: held.append(q))
        click("Back up now")
        ok("6 Back up now without an answer may still be running", s.wait_for(lambda: "may still be running" in (note().get("done") or ""), secs=60, every=2), note())
        ok("6 and is no error", not note().get("error"), note())
        shot("6-no-answer")
        s.ctx.unroute("**/api/backup/run")

        # 6, in Sheets: its own choice outlives the save
        def locale():
            v = ((api.get(s.base + "/api/me/settings").json().get("settings") or {}).get("sheets.formats") or {}).get("v")
            return (json.loads(v) if isinstance(v, str) else (v or {})).get("locale")

        # Another one than the account has now (0 or none: UK, 1: US), so both browsers can use one server.
        had = locale()
        pick = "United Kingdom" if had == 1 else "United States"
        s.open("sheets")
        reopen()
        late.clear()
        was = server()["on"]
        s.ctx.route("**/api/backup", lambda q: late.append((q, q.fetch())) if q.request.method == "POST" else q.continue_())
        click("settings:backup-daily")
        s.need(s.wait_for(lambda: "backups" in waiting(), secs=5), "the switch waits for Save (late)", waiting())
        s.click_text("settings:save")
        s.need(s.wait_for(lambda: late and server()["on"] != was, secs=30), "the server has it, its answer is held", server())
        s.click_text("settings:tab:This spreadsheet")
        s.need(s.wait_for(lambda: "select:set_locale" in targets(), secs=20), "Sheets' own tab is open")
        s.click_text("select:set_locale")
        s.click_text(f"select:set_locale:English ({pick})")
        s.click_text("settings:tab:Appearance")
        s.need(s.wait_for(lambda: "settings:tab:Appearance" in targets() and "select:set_locale" not in targets(), secs=10), "Appearance is open")
        late[0][0].fulfill(response=late[0][1])
        time.sleep(4)
        ok("6 the window stays: a choice in Sheets waits", window(), toast())
        s.ctx.unroute("**/api/backup")
        s.click_text("settings:tab:This spreadsheet")
        time.sleep(1)
        shot("6-sheets-choice-waits")
        s.click_text("settings:save")
        ok("6 and can still be saved", s.wait_for(lambda: locale() != had, secs=20), (had, locale()))
        s.open("drive")
        reopen()

        # 7
        s.click_text("settings:cancel")
        s.need(s.wait_for(lambda: not window(), secs=10), "the window is closed")
        s.ctx.route("**/api/backup", lambda q: held.append(q) if q.request.method == "GET" else q.continue_())
        s.hook("account:backups")
        ok("7 settings that never arrive: Try again", s.wait_for(lambda: "settings:backups:again" in targets(), secs=60, every=2), list(targets())[:40])
        shot("7-no-answer")
        s.ctx.unroute("**/api/backup")
        s.click_text("settings:backups:again")
        ok("7 and they are there", s.wait_for(lambda: "/backups" in targets(), secs=20))

        # 8
        s.need(idle(1), "a backup is listed", kept())
        for _ in range(2):
            n = kept()["count"]
            if n < 2:
                click("Back up now")
                s.need(idle(n + 1), "one more backup", (server(), kept()))
        listed = api.get(s.base + "/api/backup/list").json()
        newest, n = listed[0]["short"], len(listed)
        for dark in (False, True):
            if dark:
                r = api.post(s.base + "/api/me/settings", data={"changes": {"scheme": {"v": "dark"}}})
                s.need(r.status == 200, "the dark look is saved to the account", r.text()[:200])
                s.ensure_theme(True)
            reopen()
            s.need(idle(n), "the list is there", kept())
            click(f"settings:backups:delete:{newest}")
            ok(f"8 the question asks (dark {dark})", s.wait_for(lambda: kept().get("deleteAsk") == newest and kept().get("frees"), secs=30), kept())
            shot(f"8-question-{'dark' if dark else 'light'}")
            click(f"settings:backups:delete-ask:{newest}:cancel")
            ok(f"8 Cancel deletes nothing (dark {dark})", s.wait_for(lambda: not kept().get("deleteAsk"), secs=10) and len(api.get(s.base + "/api/backup/list").json()) == n)
        click(f"settings:backups:delete:{newest}")
        s.need(s.wait_for(lambda: kept().get("frees"), secs=30), "it asks again", kept())
        click(f"settings:backups:delete-ask:{newest}:confirm")
        left = lambda: [b["short"] for b in api.get(s.base + "/api/backup/list").json()]  # noqa: E731
        ok("8 Delete deletes that one only", s.wait_for(lambda: newest not in left() and len(left()) == n - 1, secs=60), left())
        s.need(s.wait_for(lambda: kept().get("count") == n - 1, secs=30), "the list shows it", kept())
        last = left()[0]
        home = Path(str(disk.parent / "data")) / "ada"
        restored = lambda: [p.name for p in home.iterdir() if p.name.startswith("Restored from")]  # noqa: E731
        had = restored()
        click(f"settings:backups:restore:{last}")
        ok("8 one click restores nothing", restored() == had)
        click(f"settings:backups:restore:{last}")
        ok("8 the second restores into a new folder", s.wait_for(lambda: len(restored()) == len(had) + 1, secs=90), (restored(), note()))
        shot("8-restored")

        # 9
        config = disk / one.rsplit("/", 1)[1] / "config"
        aside = disk / f"c510-{tag}-config.aside"
        s.need(s.wait_for(lambda: not server()["running"], secs=60), "no backup runs")
        config.rename(aside)
        try:
            reopen()
            ok("9 damaged: the error", s.wait_for(lambda: (note().get("error") or "").startswith(DAMAGED), secs=30), note())
            ok("9 and no Loading", kept().get("shown") == "failed" and kept().get("folderDamaged") is True, kept())
            s.reach("settings:backups:fresh", clip=body_box())
            shot("9-damaged")
            click("settings:backups:fresh")
            ok("9 starting again asks first", s.wait_for(lambda: kept().get("freshAsk") is True, secs=10), kept())
            s.reach("settings:backups:fresh-ask:cancel", clip=body_box())
            shot("9-start-again-question")
            click("settings:backups:fresh-ask:cancel")
        finally:
            aside.rename(config)
        reopen()
        ok("9 put right: the list is back, no error", s.wait_for(lambda: kept().get("count") == n - 1 and not note().get("error"), secs=30), (kept(), note()))
        s.click_text("settings:cancel")
    return wrong


if __name__ == "__main__":
    pos = [x for x in sys.argv[1:] if x and not x.startswith("--")]
    wrong = run(pos[0] if pos else (os.environ.get("SBK_BROWSER") or "chromium"), os.environ.get("SBK_BASE"))
    if wrong:
        sys.exit("FAIL:\n" + "\n".join(wrong))
    print("PASS", flush=True)
