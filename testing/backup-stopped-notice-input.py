#!/usr/bin/env python3
"""The line above Drive's files that tells the server's owner that backups have stopped, with a real server and real backups.
Every state is made for real; only the dates in the backup settings are set back, for nobody can wait three days:
  never      a server where backups were never set up: no line
  good       a backup that has just worked: no line
  missing    the folder is gone when the backup runs
  stopped    the backups in the folder were damaged from outside
  full       the folder's disk is full to the last byte
  long       a backup of a very big file, that began days ago; with a good one before it, and as the very first
  cut off    the server is killed during that backup
  Someone who isn't the owner sees no line in any of them, and the server doesn't answer them.
  Then "Open Settings" opens the Backups page, and the line goes without a reload once a backup works.
Run on the machine of the test server (docker), on a server of its own:
  SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/backup-stopped-notice-input.py
Exit 1 on any FAIL, 3 when the test itself couldn't make a state."""
import json, os, re, subprocess, sys, time
from datetime import datetime, timedelta, timezone
from starbase_browser import session, J
from starbase_ui import click_target, home, state, targets

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
WIDE = {"width": 1200, "height": 800}
MONTHS = "January February March April May June July August September October November December".split()
BOX = "sstest" + str(int(os.environ["SBK_BASE"].rsplit(":", 1)[1]) - 3100)
DIR = f"/srv/build/testdata/{BOX}"
SETTINGS = f"{DIR}/data/.starsheets-backup.json"
BIG = f"{DIR}/data/ada/Archive/Recordings.bin"
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what + " | " + str(d)[:500], flush=True)
    if not ok: FAILS.append(what)


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def wait(fn, secs, what):
    end = time.time() + secs
    while time.time() < end:
        try:
            if v := fn(): return v
        except Exception: pass
        time.sleep(0.5)
    invalid(f"{what}: not within {secs} s")


def docker(*a): return subprocess.run(["docker", *a], capture_output=True, text=True)


def in_box(cmd):
    r = docker("exec", BOX, "sh", "-c", cmd)
    if r.returncode: invalid(f"{cmd}: {r.stderr[:200]}")
    return r.stdout


def head(p):
    """What the page tells about the top of the folder shown."""
    return (home(p).get("tree") or {}).get("head")


def ago(days): return (datetime.now(timezone.utc) - timedelta(days=days)).strftime("%Y-%m-%dT%H:%M:%SZ")


def set_back(gone=(), **times):
    """Sets dates in the server's own backup settings; everything else in them stays as the server wrote it."""
    with open(SETTINGS) as f: s = json.load(f)
    s.update(times)
    for k in gone: s.pop(k, None)
    with open(SETTINGS + ".new", "w") as f: json.dump(s, f)
    os.replace(SETTINGS + ".new", SETTINGS)


with session() as s:
    own = s.owner_ctx()
    page = own.new_page(); page.set_viewport_size(WIDE); s.page.set_viewport_size(WIDE)
    asked, others = [], []
    page.on("response", lambda r: "api/backup/notice" in r.url and asked.append(r))
    s.page.on("request", lambda r: "api/backup/notice" in r.url and others.append(r.url))

    def get(): return own.request.get(s.base + "/api/backup").json()

    def post(path, body):
        r = own.request.post(s.base + path, data=json.dumps(body), headers=J)
        if not r.ok: invalid(f"{path}: {r.status} {r.text()[:200]}")

    def folder(to): post("/api/backup", {"to": to, "hour": 3, "on": True})

    def start():
        wait(lambda: not get()["running"], 120, "the backup before this one ends")
        was = (get()["last"] or {}).get("when")
        post("/api/backup/run", {})
        return was

    def run(ok):
        """One backup, to its end; what it said."""
        was = start()
        last = wait(lambda: (b := get()) and not b["running"] and b["last"] and b["last"]["when"] != was and b["last"], 120, "the backup ends")
        if last["ok"] != ok: invalid(f"the backup should {'work' if ok else 'fail'}: {last}")
        return last["message"]

    def day(iso):
        """The day in words, where the browser is."""
        ms = datetime.fromisoformat(iso).timestamp() * 1000
        js = "t => { const d = new Date(t); return [d.getFullYear(), d.getMonth(), d.getDate(), new Date().getFullYear()]; }"
        y, m, d, this = page.evaluate(js, ms)
        return f"{d} {MONTHS[m]}" + ("" if y == this else f" {y}")

    def open_drive(p):
        n = len(asked)
        s.goto("/?test", page=p); wait(lambda: head(p), 60, "Drive opens")
        if p is page:
            end = time.time() + 30
            while len(asked) == n and time.time() < end: page.wait_for_timeout(500)
            if len(asked) == n:
                s.shot("not-asked", page); invalid(f"Drive doesn't ask for the notice: {json.dumps(home(page))[:1500]}")
        time.sleep(2)

    def look(name, words, why=None):
        """The owner's page, then the other person's."""
        open_drive(page)
        said, answer = head(page).get("backups"), asked[-1].json()
        check(said == words, f"{name}: the owner reads", {"said": said, "wanted": words, "answer": answer})
        if why: check(re.search(why, said or ""), f"{name}: it says why", said)
        check(("drive:head:backups" in targets(page)) == bool(words), f"{name}: the line's button is {'there' if words else 'not there'}")
        s.shot(name, page)
        open_drive(s.page)
        said = head(s.page).get("backups")
        r = s.ctx.request.get(s.base + "/api/backup/notice")
        check(said is None and "drive:head:backups" not in targets(s.page) and not others, f"{name}: someone else sees no line", (said, others))
        check(r.status == 403 and "last_ok" not in r.text(), f"{name}: the server doesn't tell them", (r.status, r.text()[:120]))
        if words: s.shot(name + "-someone-else", s.page)

    if get()["set_up"]: invalid("this server has backups already: use a new one")
    look("never", None)
    check(asked[-1].json() == {"notice": None}, "never: the server answers that there is nothing to tell", asked[-1].json())

    folder("/cache/away"); run(True)
    look("good", None)

    old = ago(5)
    in_box("mv /cache/away /cache/unplugged")
    said = run(False); set_back(last_ok=old, since=old)
    stopped = f"Backups stopped. The last good one is from {day(old)}. "
    look("missing-folder", stopped + said, "isn't there|isn’t there")

    folder("/cache/hurt"); run(True)
    in_box("rm /cache/hurt/config")
    said = run(False); set_back(last_ok=old, since=old)
    look("stopped", stopped + said)

    # A small disk of its own. Starbase refuses one in memory, so the folder is chosen elsewhere and then moved.
    folder("/cache/full")
    in_box("mv /cache/full /dev/shm/full && ln -s /dev/shm/full /cache/full")
    run(True)
    in_box("head -c 3000000 /dev/urandom > /data/ada/Archive/New.bin; cat /dev/zero > /dev/shm/fill 2>/dev/null; true")
    free = in_box("df -k --output=avail /dev/shm | tail -1").strip()
    if free != "0": invalid(f"the disk isn't full: {free} KB free")
    said = run(False); set_back(last_ok=old, since=old)
    look("full-disk", stopped + "The backup disk is full.")
    check(said == "The backup disk is full.", "full-disk: Settings says so too", said)

    # A file with nothing in it takes no room, but a backup has to read it all.
    folder("/cache/long"); run(True)
    with open(BIG, "wb") as f: f.truncate(2 * 10**12)
    start(); wait(lambda: get()["running"], 30, "the long backup runs")
    time.sleep(3)
    began = ago(3)
    # The good one before it ended on its own day too.
    good = {**get()["last"], "when": old}
    set_back(started=began, last_ok=old, since=old, last=good)
    look("long", f"The backup that started on {day(began)} is still running. The last good one is from {day(old)}.")
    set_back(gone=["last_ok", "last"])
    look("long-first", f"The first backup is still running, since {day(began)}.")
    if not get()["running"]: invalid("the long backup ended too soon")

    set_back(last_ok=old, last=good)
    if docker("restart", "-t", "0", BOX).returncode: invalid("docker restart")
    wait(lambda: own.request.get(s.base + "/healthz").status == 200, 120, "the server is back")
    os.remove(BIG)
    if get()["running"]: invalid("a backup runs again already")
    look("cut-off", stopped + "The server stopped during the backup.")

    open_drive(page)
    click_target(page, "drive:head:backups")
    wait(lambda: (state(page).get("account") or {}).get("backupList"), 20, "the Backups page of Settings")
    check(True, "Open Settings opens the Backups page", state(page)["account"]["backupList"])
    s.shot("settings", page)

    open_drive(page)
    if not head(page).get("backups"): invalid("the line is gone before a backup worked")
    run(True)
    n = len(asked); time.sleep(62)
    page.mouse.move(600, 500); page.mouse.move(620, 520)
    gone = False
    for _ in range(20):
        time.sleep(1)
        if gone := head(page).get("backups") is None: break
    check(gone and len(asked) > n, "the line goes by itself, without a reload, once a backup works", asked[-1].json())

print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
sys.exit(1 if FAILS else 0)
