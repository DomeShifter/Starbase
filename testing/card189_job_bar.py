#!/usr/bin/env python3
# Last updated: 2026-12-05T11:38:23Z
"""Card 189 slice 5: real-input check of the shared job bar (big Bin and Move in Drive, Bin in Photos).
Built on card177_drive_smoke.py (sign-in, folders, hooks, API paths) and card250_photos_homes_input.py (Photos).
    card189_job_bar.py --testn N [--runs chromium:1280:dark,chromium:960:light,firefox:1280:dark,photos:1280,photos:960]
Drive run: 40 files Ctrl+A + Delete -> bin job, bar title, settles, Undo on the bar -> restore job, all back;
300 files Delete + Cancel at once -> cancelled, done part stays binned, Undo offered; 300 files Delete + reload
-> the bar comes back (snapshot home.batch.reloaded); 30 own + 2 of bob's (view-only share) found by a search,
Ctrl+A + Delete -> refused 2; 40 files Move to… (right-click menu, picker) -> move job, Undo -> all back; smoke.
Photos run (always dark, chromium): 30 pictures, Ctrl+A + Delete -> bin job on the bar.
Every check that finds no data FAILS. Exit 1 on any FAIL. One-off: delete at merge unless the lead keeps it."""
import argparse
import faulthandler
import http.cookiejar
import io
import json
import os
import subprocess
import sys
import time
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

q = lambda p: urllib.parse.quote(p, safe="")  # noqa: E731
FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def log(line):
    print(line, flush=True)
    try:
        with open("shots/progress.log", "a") as f:
            f.write(line + "\n")
    except OSError:
        pass


class User:
    """A second sign-in (urllib, own cookies), apart from the browser's."""
    def __init__(self, base, who="bob"):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", json.dumps({"username": who, "password": who + "spassword" if who == "bob" else who + "password"}).encode(), "application/json")

    def call(self, m, path, data=None, ctype="application/json"):
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None:
            rq.add_header("Content-Type", ctype)
        with self.op.open(rq, timeout=60) as r:
            b = r.read()
        return json.loads(b) if b else {}


def png(i):
    from PIL import Image
    b = io.BytesIO()
    Image.new("RGB", (48, 36), ((i * 37) % 256, (i * 91) % 256, (i * 53 + 17) % 256)).save(b, "PNG")
    return b.getvalue()


RELOAD_ONLY = 0


def run(browser, width, theme, photos, testn):
    res = []
    tag = f"{browser}-{width}-{'photos' if photos else theme}"

    def ok(name, cond, detail=""):
        res.append(bool(cond)); log(f"{'PASS' if cond else 'FAIL'} [{tag}] {name} {'' if cond else str(detail)[:400]}")

    def step(msg):
        faulthandler.dump_traceback_later(600, exit=True, file=STACKS)
        log(f"  [{tag}] {msg}")

    step("start")
    with Session(browser, testn=testn, theme=None if photos else theme) as s:
        s.sign_in("ada")
        s.pg.set_viewport_size({"width": width, "height": 720 if width >= 1280 else 640})
        s.open("drive")
        s.pg.set_default_timeout(30000)
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        job = lambda: s.snapshot("home.batch") or {}  # noqa: E731
        files = lambda: s.snapshot("home.files") or []  # noqa: E731

        def call(*a):
            return s.pg.evaluate("([f, a]) => (eval(f))(a)", [FETCH, list(a)])
        req = s.ctx.request

        def folder(parent, name):
            r = req.post(f"{s.base}/api/folders?path={q(parent)}&name={q(name)}")
            assert r.status in (200, 201), f"folder {name}: {r.status}"
            return r.json()["path"]

        def upload(parent, name, data):
            r = req.post(f"{s.base}/api/files?folder={q(parent)}&name={q(name)}&as_is=1", data=data)
            assert r.status in (200, 201), f"upload {name}: {r.status}"
            return r.json().get("id")
        listing = lambda: call("GET", "api/files", None)[1]["files"]  # noqa: E731
        in_folder = lambda d: [f["name"] for f in listing() if f["folder"] == d]  # noqa: E731
        settled = lambda: job().get("state") in ("done", "cancelled", "failed")  # noqa: E731

        def hold_bar():
            """Pointer onto the done bar, as a person reading it: the app keeps it while hovered
            (8 s otherwise, like the shared Undo toast). Without this, slow checks outlive it (r3)."""
            r = tg().get("job-bar")
            if r:
                s._at((r[0] + r[2]) / 2 if len(r) == 4 else r[0], (r[1] + r[3]) / 2 if len(r) == 4 else r[1])
            return bool(r)
        root = folder("ada", s.unique("C189") + tag.replace("-", ""))  # one root per pass: Photos keeps a deleted folder's (empty) listing

        def seed_fast(name, n):
            """Many files in parallel (ada's urllib sign-in): a Cancel test needs a job that runs for seconds."""
            from concurrent.futures import ThreadPoolExecutor
            d = folder(root, name); me = User(s.base, "ada")
            with ThreadPoolExecutor(12) as ex:
                list(ex.map(lambda i: me.call("POST", f"api/files?folder={q(d)}&name=f{i:05}.txt&as_is=1", f"c189 {i}".encode(), "application/octet-stream"), range(n)))
            return d

        def seed(name, n, data=lambda i: f"c189 {i} {time.time()}".encode(), ext="txt"):
            d = folder(root, name)
            for i in range(n):
                upload(d, f"f{i:04}.{ext}", data(i))
            return d

        def show(d):
            s.hook("home:search", text=""); s.hook("home:folder", path=d); s.hook("home:refresh")
            assert s.wait_for(lambda: len([f for f in files() if f.get("rect")]) >= 3, secs=20), ("no rows", d, len(files()))

        def click_row(i=0, button=1):
            r = [f for f in files() if f.get("rect")][i]["rect"]
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2, button=button)

        def select_all(n):
            click_row(0)
            s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= 1, secs=5)
            s.key("ctrl+a")
            return s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= n, secs=5)

        if photos:
            step("photos: seed 30 pictures")
            d = seed("Pics", 30, data=png, ext="png")
            s.hook("home:photos", on=True); time.sleep(2.5)
            s.hook("home:photos:tab", tab="photos"); time.sleep(3)
            s.hook("home:photos:folder", path=d); time.sleep(4)
            ok("Photos: the folder shows 30", s.wait_for(lambda: (s.snapshot("home.photos.count") or 0) >= 30, secs=30), s.snapshot("home.photos.count"))
            s.click_xy(width // 2, 360); s.key("Escape")
            s.key("ctrl+a"); s.key("Delete", settle=0.3)
            ok("Photos: Delete of 30 runs as a bin job", s.wait_for(lambda: job().get("op") == "bin" and job().get("total") == 30, secs=15), job())
            s.shot(f"{tag}-running")
            ok("Photos: job settles, bar says Bin", s.wait_for(settled, secs=90) and "Bin" in str(job().get("bar")), job())
            ok("Photos: Undo on the bar", s.wait_for(lambda: "job-bar:undo" in tg(), secs=5, every=0.1), [k for k in tg() if "job" in k])
            hold_bar()
            ok("Photos: server folder empty", s.wait_for(lambda: not in_folder(d), secs=10), len(in_folder(d)))
            s.shot(f"{tag}-done")
            ok("Photos: done bar stays while hovered", "job-bar:undo" in tg(), [k for k in tg() if "job" in k])
        elif RELOAD_ONLY:
            N = 6000
            for i in range(1, RELOAD_ONLY + 1):
                step(f"reload-only {i}/{RELOAD_ONLY}: {N} files")
                d = seed_fast(f"Reload{i}", N); show(d)
                select_all(N); s.key("Delete", settle=0.2)
                s.wait_for(lambda: bool(job().get('id')) and job().get('state') == 'running', secs=15, every=0.1)
                t0 = time.time(); before = job()
                s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=120000)
                t1 = time.time()
                srv = [{k: r.get(k) for k in ("job", "state", "done", "total")} for r in (req.get(f"{s.base}/api/files/batch").json() or [])]
                time.sleep(2)
                came = s.wait_for(lambda: job().get("reloaded") is True, secs=30)
                log(f"  [{tag}] reload {i}: before {before.get('id')} done {before.get('done')}/{before.get('total')}; page ready after {t1 - t0:.1f}s; server jobs then {srv}; after: {job()}")
                ok(f"reload {i}: the bar comes back", came, job())
                s.wait_for(settled, secs=180)
                call("DELETE", f"api/folders?path={q(d)}", None)
        else:
            step("bin 40")
            d = seed("Bin", 40); show(d)
            ok("Ctrl+A selects 40", select_all(40), s.snapshot("home.selected"))
            s.key("Delete", settle=0.3)
            ok("Delete of 40 runs as a bin job", s.wait_for(lambda: job().get("op") == "bin" and job().get("total") == 40, secs=15), job())
            s.shot(f"{tag}-running")
            ok("bin job settles done", s.wait_for(settled, secs=90) and job().get("state") == "done" and job().get("done") == 40, job())
            hold_bar()
            ok("bar title: 40 items moved to the Bin", "40" in str(job().get("bar")) and "Bin" in str(job().get("bar")), job().get("bar"))
            ok("server: folder empty", not in_folder(d), len(in_folder(d)))
            s.shot(f"{tag}-done")
            ok("Undo on the bar", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
            s.click_text("job-bar:undo")
            ok("Undo runs one restore job", s.wait_for(lambda: job().get("op") == "restore", secs=15), job())
            ok("restore settles, 40 back", s.wait_for(settled, secs=90) and s.wait_for(lambda: len(in_folder(d)) == 40, secs=20), (job(), len(in_folder(d))))
            s.shot(f"{tag}-undone")

            big = width == 1280 and theme == "dark"  # Cancel/reload need a job that runs for seconds: 1500 files, two passes only
            if big:
              N = 6000  # 1500 binned before the click landed (r2: done 1500): the server does chunks with a 10 ms pause
              step(f"cancel {N}")
              d = seed_fast("Cancel", N); show(d)
              # The server may finish all N before the click lands (a fast box, Chromium drawing
              # the 6000-row selection first: r7 done 6000 at the click). Such an attempt proves
              # nothing about Cancel: it is undone (checked) and the real input is repeated, at
              # most 5 times (a Cancel that reached the server after the last chunk also counts as raced: r9 attempt 2, cancelling at 3800 yet all 6000 binned). Every check below is made on the attempt the click reached.
              for attempt in range(1, 6):
                  ok(f"Ctrl+A selects {N}", select_all(N), s.snapshot("home.selected"))
                  s.key("Delete", settle=0.0)
                  ok("cancel: bar has Cancel while running", s.wait_for(lambda: "job-bar:cancel" in tg(), secs=15, every=0.05), (job(), [k for k in tg() if "job" in k]))
                  cr = tg().get("job-bar:cancel")
                  if cr:
                      s.click_xy(cr[0], cr[1], settle=0.0)  # targets are centres: click the moment it shows
                      log(f"  [{tag}] attempt {attempt}: cancel target {cr} job {job()}")
                  s.shot(f"{tag}-cancel-clicked")
                  # Stop at the first sign of the click (cancelling) or of an end: a finished job's bar goes after 8 s, so hold it at once and read the job ONCE (m271: a second read found the bar gone and the attempt was not repeated).
                  took = s.wait_for(lambda: job().get("cancelling") is True or job().get("state") in ("cancelled", "done"), secs=5, every=0.05)
                  hold_bar()
                  j = job()
                  took = took and (j.get("cancelling") is True or j.get("state") == "cancelled")
                  log(f"  [{tag}] after Cancel click: cancelling={j.get('cancelling')} job {j} target now {tg().get('job-bar:cancel')}")
                  if attempt == 5 or j.get("state") != "done" or (j.get("done") or 0) < N:
                      break
                  log(f"  [{tag}] attempt {attempt}: the job finished all {N} before the click: Undo, then again")
                  ok("raced attempt: Undo offered", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
                  hs = lambda: {k: (s.snapshot("home") or {}).get(k) for k in ("note", "undo", "undoWaiting", "undoing", "undoDone", "error", "batch")}  # noqa: E731
                  log(f"  [{tag}] raced: before Undo click {hs()} target {tg().get('job-bar:undo')}")
                  s.click_text("job-bar:undo")
                  time.sleep(0.5)
                  log(f"  [{tag}] raced: after Undo click {hs()}")
                  s.shot(f"{tag}-raced-undo-clicked")
                  ok(f"raced attempt: Undo puts all {N} back", s.wait_for(lambda: len(in_folder(d)) == N, secs=180) and s.wait_for(settled, secs=60), len(in_folder(d)))
                  step(f"cancel {N} attempt {attempt + 1}")
                  show(d)
              ok("cancel: the click reaches the app (cancelling)", took, job())
              ok("cancel: settles cancelled", s.wait_for(settled, secs=90) and job().get("state") == "cancelled", job())
              done_n, left = job().get("done") or 0, len(in_folder(d))
              ok(f"cancel: done part stays binned (done {done_n}, left {left} of {N})", 0 < done_n < N and done_n + left == N, job())
              ok("cancel: the bar says Cancelled", job().get("bar") == "Cancelled", job().get("bar"))
              ok("cancel: Undo offered", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
              s.shot(f"{tag}-cancelled")
              if "job-bar:undo" in tg():
                  s.click_text("job-bar:undo")
                  ok(f"cancel: Undo puts all {N} back", s.wait_for(lambda: len(in_folder(d)) == N, secs=180), len(in_folder(d)))

              step("reload 1500")
              # r8: the Undo restore of the Cancel case was still a running job here, so the wait below matched IT
              # and the page reloaded before the new bin job existed. Let it settle and wait for a NEW job id.
              s.wait_for(settled, secs=180); prev = job().get("id")
              d = seed_fast("Reload", N); show(d)  # 1500 ended before the reloaded page asked (r3): only a running job comes back
              select_all(N); s.key("Delete", settle=0.2)
              # r9: waiting for the TAB to show the job lost ~3,600 of 6,000 items (poll interval), and the rest finished
              # while the page reloaded (1.1 s). Ask the server directly and reload the moment its new bin job runs.
              seen = {r.get("job") for r in (req.get(f"{s.base}/api/files/batch").json() or [])}
              s.wait_for(lambda: any(r.get("job") not in seen and r.get("state") == "running" for r in (req.get(f"{s.base}/api/files/batch").json() or [])), secs=15, every=0.05)  # the server must have named the job before the page goes
              t0 = time.time(); before = job()
              s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=120000)
              t1 = time.time()
              srv = [{k: r.get(k) for k in ("job", "state", "done", "total")} for r in (req.get(f"{s.base}/api/files/batch").json() or [])]
              time.sleep(2)
              came = s.wait_for(lambda: job().get("reloaded") is True, secs=30)
              log(f"  [{tag}] reload: before {before.get('id')} {before.get('op')} {before.get('state')} {before.get('done')}/{before.get('total')} (prev {prev}); page ready after {t1 - t0:.1f}s; server jobs then {srv}; after: {job()}")
              ok("reload: the bar comes back", came, job())
              s.shot(f"{tag}-reloaded")
              s.wait_for(settled, secs=120)

            step("refused: bob bins 30 own + 2 of ada's view-only (ada is the server owner: she may bin anything)")
            key = s.unique("c189r").lower() + tag.replace("-", "")
            af = folder("ada", s.unique("RO") + tag.replace("-", ""))  # name must NOT match the search: a folder in the selection takes the per-item path
            for i in range(2):
                upload(af, f"{key}-ada{i}.txt", b"ro %d" % i)
            r = req.post(f"{s.base}/api/folders/sharing?path={q(af)}", data=json.dumps({"people": {"bob": "view"}}), headers={"content-type": "application/json"})
            assert r.status in (200, 204), f"share {r.status}"
            ada = User(s.base, "ada")
            s.sign_in("bob"); s.open("drive")
            od = folder("bob", s.unique("Own") + tag.replace("-", ""))
            for i in range(30):
                upload(od, f"{key}-own{i:02}.txt", f"own {i}".encode())
            s.hook("home:refresh"); time.sleep(2); s.hook("home:search", text=key); time.sleep(3)
            ok("bob's search lists 32 (2 of ada's)", s.wait_for(lambda: len([f for f in files() if key in f["name"]]) >= 32, secs=20), len(files()))
            select_all(32); s.key("Delete", settle=0.3)
            ok("refused: job settles, 2 refused", s.wait_for(settled, secs=90) and job().get("refused") == 2, job())
            kept = [f for f in ada.call("GET", "api/files")["files"] if f["folder"] == af]
            ok("refused: bob's 30 binned, ada's 2 kept", not in_folder(od) and len(kept) == 2, (len(in_folder(od)), len(kept)))
            s.shot(f"{tag}-refused")
            s.hook("home:search", text="")
            call("DELETE", f"api/folders?path={q(od)}", None)
            s.sign_in("ada"); s.open("drive")
            call("DELETE", f"api/folders?path={q(af)}", None)

            step("move 40")
            src = seed("Src", 40); dest = folder(root, "Dest"); show(src)
            select_all(40)
            click_row(1, button=3)
            menu = lambda: s.snapshot("home.menu") or []  # noqa: E731
            ok("menu has Move to…", s.wait_for(lambda: any(m["label"] == "Move to…" for m in menu()), secs=6), [m.get("label") for m in menu()])
            # r8 (after card 270's scroll-wrapped menus): the first rect read was stale, the menu moved up to fit the
            # 720 tall window and the click hit the selection bar's Share. Click only once the rect holds still.
            rect_of = lambda: next((m["rect"] for m in menu() if m["label"] == "Move to…"), None)  # noqa: E731
            r, last = None, None
            for _ in range(20):
                time.sleep(0.25); r = rect_of()
                if r and r == last: break
                last = r
            # r9: the row sat at the bottom edge of the menu's visible area (rect y 694-726, window 720): wheel it into
            # view inside the menu first, as testing/card270_menu_fits_input.py does.
            for _ in range(12):
                r = rect_of(); ar = tg().get("menu:area"); az = (s.snapshot("target_sizes") or {}).get("menu:area")
                if not (r and ar and az):
                    break
                y0, y1, cy = ar[1] - az[1] / 2, ar[1] + az[1] / 2, (r[1] + r[3]) / 2
                if y0 + 2 <= r[1] and r[3] <= y1 - 2 and cy <= s.pg.viewport_size["height"]:
                    break
                s.pg.mouse.move(ar[0], ar[1]); s.pg.mouse.wheel(0, 150 if cy > y1 - 2 else -150); time.sleep(0.5)
            log(f"  [{tag}] move: menu row rect {r}, menu:area {tg().get('menu:area')} size {(s.snapshot('target_sizes') or {}).get('menu:area')}")
            if r:
                s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
            ok("picker opens for 40", s.wait_for(lambda: mv().get("count") == 40, secs=8), {k: mv().get(k) for k in ("count", "crumbs")})
            ok("picker Back to the parent", s.wait_for(lambda: "drive:move:back" in tg() and not mv().get("loading"), secs=10), [k for k in tg() if k.startswith("drive:move")][:12])
            if "drive:move:back" in tg():
                s.click_text("drive:move:back")
                ok("picker lists Dest", s.wait_for(lambda: "drive:move:row:Dest" in tg() and not mv().get("loading"), secs=8), (mv().get("at"), [k for k in tg() if k.startswith("drive:move")][:12]))
                s.click_text("drive:move:row:Dest")
                ok("picker in Dest, Move here on", s.wait_for(lambda: str(mv().get("at", "")).endswith("/Dest") and mv().get("main_on"), secs=8), {k: mv().get(k) for k in ("at", "main", "main_on")})
                s.click_text("drive:move:main")
            ok("Move runs as a move job", s.wait_for(lambda: job().get("op") == "move" and job().get("total") == 40, secs=15), job())
            s.shot(f"{tag}-move-running")
            # The done bar hides itself after DONE_FOR (r3: slow checks first -> the Undo click came as it went): shot + click first.
            ok("move settles", s.wait_for(settled, secs=90), job())
            hold_bar()
            ok("move bar names Dest", "Dest" in str(job().get("bar")), job().get("bar"))
            s.shot(f"{tag}-move-done")
            u = tg().get("job-bar:undo")
            ok("move: Undo on the bar", u, [k for k in tg() if "job" in k])
            ok("move: 40 in Dest", len(in_folder(dest)) == 40, len(in_folder(dest)))
            if u:
                s.click_xy(u[0], u[1], settle=0.5)
                log(f"  [{tag}] after move Undo: {job()} error={s.snapshot('home.error')}")
                ok("move Undo: 40 back in Src", s.wait_for(lambda: len(in_folder(src)) == 40, secs=90), len(in_folder(src)))

            step("smoke")
            s.key("Escape"); show(src)
            fr = [f for f in files() if f.get("rect")]
            click_row(0)
            ok("smoke: click selects a row", s.wait_for(lambda: (s.snapshot("home.selected") or 0) >= 1, secs=4), s.snapshot("home.selected"))
            y0 = fr[0]["rect"][1]
            s._at(width // 2, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"], check=True); time.sleep(1.0)
            y1 = next((f["rect"][1] for f in files() if f["name"] == fr[0]["name"] and f.get("rect")), None)
            ok("smoke: wheel scrolls the list", y1 is None or y1 < y0 - 20, (y0, y1))
        call("DELETE", f"api/folders?path={q(root)}", None)
    faulthandler.cancel_dump_traceback_later()
    return res


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--runs", default="chromium:1280:dark,chromium:960:dark,chromium:1280:light,firefox:1280:dark,photos:1280,photos:960")
    ap.add_argument("--remote", action="store_true")
    ap.add_argument("--reload-only", type=int, default=0, help="only the reload case, N times (m271 regression check)")
    args = ap.parse_args()
    RELOAD_ONLY = args.reload_only
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots/b189e")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-c189", env="set -o pipefail &&", shots_to=shots))
    Path("shots").mkdir(exist_ok=True); Path("shots/progress.log").write_text("")
    STACKS = open("shots/stacks.log", "w")
    total = []
    for spec in args.runs.split(","):
        p = spec.split(":")
        photos = p[0] == "photos"
        br, width, theme = ("chromium", int(p[1]), "dark") if photos else (p[0], int(p[1]), p[2])
        log(f"=== {spec}  SBK browser: {br}")
        try:
            r = run(br, width, theme, photos, args.testn)
            log(f"RESULT [{spec}] {sum(r)}/{len(r)}"); total.append(bool(r) and all(r))
        except Exception as e:  # noqa: BLE001
            log(f"FAIL [{spec}] exception: {e!r}"); total.append(False)
    print("PASS" if all(total) else "FAIL")
    sys.exit(0 if all(total) else 1)
