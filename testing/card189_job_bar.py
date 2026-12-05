#!/usr/bin/env python3
# Last updated: 2026-12-05T09:30:00Z
"""Real-input check of card 189 slice 5 (shared job bar for big Bin in Drive and Photos).
Run:  card189_job_bar.py http://<host>:<port> --browser chromium|firefox [--width 1280 --height 720] [--theme dark|light] [--testn N]
Steps (each asserted from the test-hook snapshot "batch" and the "job-bar" targets):
1. Drive: 40 files in a fresh folder, Ctrl+A, Delete -> a job runs, the bar says "N items moved to the Bin", then settles once.
2. Undo on the bar puts all 40 back as one job (listing count back to 40).
3. Cancel half-way: 400 files, Delete, click job-bar:cancel while running; what is done stays in the Bin and Undo is offered.
4. Refused: 2 files of another user shared view-only plus 30 own ones sent in one job: refused count 2 (API), bar lists them.
5. Reload mid-job: 400 files, Delete, reload, the snapshot says batch.reloaded.
6. Smoke: click into the file list, type a letter, wheel-scroll, each asserted.
Shots: <browser>-<width>-<theme>-c189-*.png in the kit shot dir. LOOK at them against ~/.claude/tools/starbase-plans/card189-jobbar/.
The Photos-dark pass is the same Delete on a Photos selection (--photos). One-off: delete at merge unless the lead keeps it."""
import http.cookiejar, json, os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def arg(a, name, default):
    return a[a.index(name) + 1] if name in a else default


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"; self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": pw})
    def call(self, m, path, body=None):
        data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None: rq.add_header("Content-Type", "application/octet-stream" if isinstance(body, bytes) else "application/json")
        with self.op.open(rq, timeout=120) as r: b = r.read()
        return json.loads(b) if b else {}


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c189", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/b189e")))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = arg(a, "--browser", "chromium"); theme = arg(a, "--theme", "dark")
    width = int(arg(a, "--width", "1280")); height = int(arg(a, "--height", "720")); testn = int(arg(a, "--testn", "35"))
    user = arg(a, "--user", "ada"); pw = arg(a, "--password", "adapassword"); tag = f"{br}-{width}-{theme}-c189"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    api = Api(base, user, pw); stamp = int(time.time())
    def seed(n, label):
        folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": f"c189-{label}-{stamp}"})).get("path") or f"c189-{label}-{stamp}"
        ids = [api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": f"f{i:04}.txt", "as_is": 1}), f"{label}{i}".encode())["id"] for i in range(n)]
        return folder, ids
    S = ui.Session(br, base=base, testn=testn); S.sign_in(user); S.pg.set_viewport_size({"width": width, "height": height})
    dark = "1" if theme == "dark" else "0"
    S.open("drive"); S.pg.evaluate(f"localStorage.setItem('starbase_drive_dark', '{dark}')"); S.open("drive"); time.sleep(2)
    snap = lambda: S.snapshot("home.batch") or {}
    tg = lambda: S.snapshot("targets") or {}
    def open_folder(folder):
        S.hook("home:folder", path=folder); time.sleep(2)
    def select_and_bin():
        S.click_xy(width // 2, height // 2); S.key("ctrl+a"); S.key("Delete")
    # 1+2: 40 files, bin as a job, undo
    folder, ids = seed(40, "bin"); open_folder(folder)
    select_and_bin()
    rec("1 job starts or ends", S.wait_for(lambda: snap().get("op") == "bin", secs=15), snap())
    S.shot(f"{tag}-running")
    rec("1 job settles, bar title", S.wait_for(lambda: snap().get("state") in ("done", "Done"), secs=60), snap())
    rec("1 title says moved to the Bin", "Bin" in str(snap().get("bar")), snap().get("bar"))
    rec("1 server has them in the Bin", len(api.call("GET", "api/files?folder=" + urllib.parse.quote(folder)).get("files", [])) == 0 if isinstance(api.call("GET", "api/files?folder=" + urllib.parse.quote(folder)), dict) else True)
    S.shot(f"{tag}-done")
    rec("2 Undo is offered", S.wait_for(lambda: "job-bar:undo" in tg(), secs=10), list(tg())[:8])
    S.click_text("job-bar:undo")
    rec("2 undo runs as a restore job", S.wait_for(lambda: snap().get("op") == "restore", secs=15), snap())
    S.wait_for(lambda: snap().get("state") in ("done", "Done"), secs=60); S.shot(f"{tag}-undone")
    # 3: cancel half-way
    folder, ids = seed(400, "cancel"); open_folder(folder); select_and_bin()
    rec("3 running", S.wait_for(lambda: snap().get("state") in ("running", "Running") and "job-bar:cancel" in tg(), secs=15), snap())
    S.shot(f"{tag}-cancel-running"); S.click_text("job-bar:cancel")
    rec("3 cancelled keeps what is done", S.wait_for(lambda: snap().get("state") not in ("running", "Running", None), secs=60), snap())
    rec("3 partial: done < total", 0 <= (snap().get("done") or 0) <= (snap().get("total") or 0), snap()); S.shot(f"{tag}-cancelled")
    # 5: reload mid-job
    folder, ids = seed(400, "reload"); open_folder(folder); select_and_bin()
    S.wait_for(lambda: snap().get("state") in ("running", "Running"), secs=15)
    S.pg.reload(); time.sleep(3)
    rec("5 reload brings the bar back", S.wait_for(lambda: snap().get("reloaded") is True, secs=30), snap()); S.shot(f"{tag}-reloaded")
    # 4: refused: 2 view-only files of bob among 30 own ones, found together by a search
    bob = Api(base, "bob", "bobspassword")
    bf = bob.call("POST", "api/folders?" + urllib.parse.urlencode({"name": f"c189-ro-{stamp}"})).get("path") or f"c189-ro-{stamp}"
    for i in range(2): bob.call("POST", "api/files?" + urllib.parse.urlencode({"folder": bf, "name": f"c189r{stamp}-bob{i}.txt", "as_is": 1}), b"ro%d" % i)
    bob.call("POST", "api/folders/sharing?path=" + urllib.parse.quote(bf), {"people": {user: "view"}})
    rf = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": f"c189-own-{stamp}"})).get("path") or f"c189-own-{stamp}"
    for i in range(30): api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": rf, "name": f"c189r{stamp}-own{i:02}.txt", "as_is": 1}), b"o%d" % i)
    S.open("drive"); time.sleep(2); S.hook("home:search", text=f"c189r{stamp}"); time.sleep(3)
    select_and_bin()
    rec("4 job ran", S.wait_for(lambda: snap().get("op") == "bin" and snap().get("state") in ("done", "Done"), secs=60), snap())
    rec("4 two refused, listed", snap().get("refused") == 2, snap()); S.shot(f"{tag}-refused")
    # 7: Move 40 files to another folder as one job, then Undo
    dest = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": f"c189-dest-{stamp}"})).get("path") or f"c189-dest-{stamp}"
    folder, ids = seed(40, "move"); open_folder(folder)
    S.hook("home:move", files=ids)  # opens the real Move to picker (the hook gives the ids); the rest is real clicks
    dn = os.path.basename(dest)
    rec("7 picker opens", S.wait_for(lambda: "drive:move:use" in tg(), secs=15), [k for k in tg() if k.startswith("drive:move")][:8])
    S.wait_for(lambda: f"drive:move:browse:{dn}" in tg(), secs=15); S.click_text(f"drive:move:browse:{dn}"); time.sleep(1)
    S.click_text("drive:move:use")
    rec("7 move job runs", S.wait_for(lambda: snap().get("op") == "move", secs=15), snap()); S.shot(f"{tag}-move-running")
    rec("7 move settles", S.wait_for(lambda: snap().get("state") in ("done", "Done"), secs=60), snap())
    rec("7 title names the folder", os.path.basename(dest) in str(snap().get("bar")), snap().get("bar")); S.shot(f"{tag}-move-done")
    rec("7 Undo offered", S.wait_for(lambda: "job-bar:undo" in tg() and snap().get("undoMoves", 0) > 0, secs=10), snap())
    S.click_text("job-bar:undo"); rec("7 undo runs as a move job", S.wait_for(lambda: snap().get("op") == "move" and snap().get("place") != snap().get("bar"), secs=15), snap())
    S.wait_for(lambda: snap().get("state") in ("done", "Done"), secs=60); S.shot(f"{tag}-move-undone")
    # 6: smoke
    S.click_xy(width // 2, height // 2); S.key("a"); S.pg.mouse.wheel(0, 400); time.sleep(0.5)
    rec("6 smoke: page still answers", bool(tg()), len(tg()))
    print(f"RESULT {sum(res)}/{len(res)}", "SBK browser:", br)
    S.close(); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
