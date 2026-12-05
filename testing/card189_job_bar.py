#!/usr/bin/env python3
# Last updated: 2026-12-05T11:03:00Z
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


class Bob:
    """bob's own sign-in (urllib, own cookies): the browser context stays ada's."""
    def __init__(self, base):
        self.base = base.rstrip("/") + "/"
        self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", json.dumps({"username": "bob", "password": "bobspassword"}).encode(), "application/json")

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


def run(browser, width, theme, photos, testn):
    res = []
    tag = f"{browser}-{width}-{'photos' if photos else theme}"

    def ok(name, cond, detail=""):
        res.append(bool(cond)); log(f"{'PASS' if cond else 'FAIL'} [{tag}] {name} {'' if cond else str(detail)[:400]}")

    def step(msg):
        faulthandler.dump_traceback_later(240, exit=True, file=STACKS)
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
        root = folder("ada", s.unique("C189"))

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
            s.click_xy(width // 2, 360); s.key("Escape")
            s.key("ctrl+a"); s.key("Delete", settle=0.3)
            ok("Photos: Delete of 30 runs as a bin job", s.wait_for(lambda: job().get("op") == "bin" and job().get("total") == 30, secs=15), job())
            s.shot(f"{tag}-running")
            ok("Photos: job settles, bar says Bin", s.wait_for(settled, secs=90) and "Bin" in str(job().get("bar")), job())
            ok("Photos: server folder empty", s.wait_for(lambda: not in_folder(d), secs=10), len(in_folder(d)))
            s.shot(f"{tag}-done")
            ok("Photos: Undo on the bar", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
        else:
            step("bin 40")
            d = seed("Bin", 40); show(d)
            ok("Ctrl+A selects 40", select_all(40), s.snapshot("home.selected"))
            s.key("Delete", settle=0.3)
            ok("Delete of 40 runs as a bin job", s.wait_for(lambda: job().get("op") == "bin" and job().get("total") == 40, secs=15), job())
            s.shot(f"{tag}-running")
            ok("bin job settles done", s.wait_for(settled, secs=90) and job().get("state") == "done" and job().get("done") == 40, job())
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
              step("cancel 1500")
              d = seed("Cancel", 1500); show(d)
              ok("Ctrl+A selects 1500", select_all(1500), s.snapshot("home.selected"))
              s.key("Delete", settle=0.2)
              ok("cancel: bar has Cancel while running", s.wait_for(lambda: "job-bar:cancel" in tg(), secs=15), (job(), [k for k in tg() if "job" in k]))
              if "job-bar:cancel" in tg():
                  s.click_text("job-bar:cancel")
              s.shot(f"{tag}-cancel-clicked")
              ok("cancel: settles cancelled", s.wait_for(settled, secs=90) and job().get("state") == "cancelled", job())
              done_n, left = job().get("done") or 0, len(in_folder(d))
              ok(f"cancel: done part stays binned (done {done_n}, left {left} of 1500)", 0 < done_n < 1500 and done_n + left == 1500, job())
              ok("cancel: Undo offered", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
              s.shot(f"{tag}-cancelled")
              if "job-bar:undo" in tg():
                  s.click_text("job-bar:undo")
                  ok("cancel: Undo puts all 1500 back", s.wait_for(lambda: len(in_folder(d)) == 1500, secs=120), len(in_folder(d)))

              step("reload 1500")
              d = seed("Reload", 1500); show(d)
              select_all(1500); s.key("Delete", settle=0.2)
              s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=120000); time.sleep(2)
              ok("reload: the bar comes back", s.wait_for(lambda: job().get("reloaded") is True, secs=30), job())
              s.shot(f"{tag}-reloaded")
              s.wait_for(settled, secs=120)

            step("refused: 30 own + 2 of bob's view-only")
            key = s.unique("c189r").lower()
            bob = Bob(s.base)
            bf = bob.call("POST", f"api/folders?path=bob&name={q(s.unique('RO'))}")["path"]  # name must NOT match the search: a folder in the selection takes the per-item path
            for i in range(2):
                bob.call("POST", f"api/files?folder={q(bf)}&name={key}-bob{i}.txt&as_is=1", b"ro %d" % i, "application/octet-stream")
            bob.call("POST", f"api/folders/sharing?path={q(bf)}", json.dumps({"people": {"ada": "view"}}).encode())
            od = folder(root, "Own")
            for i in range(30):
                upload(od, f"{key}-own{i:02}.txt", f"own {i}".encode())
            s.hook("home:refresh"); time.sleep(2); s.hook("home:search", text=key); time.sleep(3)
            ok("search lists 32 (2 of bob's)", s.wait_for(lambda: len([f for f in files() if key in f["name"]]) >= 32, secs=20), len(files()))
            select_all(32); s.key("Delete", settle=0.3)
            ok("refused: job settles, 2 refused", s.wait_for(settled, secs=90) and job().get("refused") == 2, job())
            kept = [f for f in bob.call("GET", "api/files")["files"] if f["folder"] == bf]
            ok("refused: 30 own binned, bob's 2 kept", not in_folder(od) and len(kept) == 2, (len(in_folder(od)), len(kept)))
            s.shot(f"{tag}-refused")
            s.hook("home:search", text="")

            step("move 40")
            src = seed("Src", 40); dest = folder(root, "Dest"); show(src)
            select_all(40)
            click_row(1, button=3)
            menu = lambda: s.snapshot("home.menu") or []  # noqa: E731
            ok("menu has Move to…", s.wait_for(lambda: any(m["label"] == "Move to…" for m in menu()), secs=6), [m.get("label") for m in menu()])
            r = next((m["rect"] for m in menu() if m["label"] == "Move to…"), None)
            if r:
                s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
            ok("picker opens for 40", s.wait_for(lambda: mv().get("count") == 40, secs=8), {k: mv().get(k) for k in ("count", "crumbs")})
            crumb = f"drive:move:crumb:{len(mv().get('crumbs') or [0, 0]) - 2}"
            ok("picker crumb to the parent", s.wait_for(lambda: crumb in tg() and not mv().get("loading"), secs=10), (mv(), [k for k in tg() if k.startswith("drive:move")][:12]))
            if crumb in tg():
                s.click_text(f"drive:move:crumb:{len(mv()['crumbs']) - 2}")
                s.wait_for(lambda: "Dest" in mv().get("folders", []), secs=6)
                s.click_text("drive:move:browse:Dest")
                s.wait_for(lambda: mv().get("main") == "Move to Dest", secs=6)
                s.click_text("drive:move:use")
            ok("Move runs as a move job", s.wait_for(lambda: job().get("op") == "move" and job().get("total") == 40, secs=15), job())
            s.shot(f"{tag}-move-running")
            ok("move settles, 40 in Dest", s.wait_for(settled, secs=90) and s.wait_for(lambda: len(in_folder(dest)) == 40, secs=20), (job(), len(in_folder(dest))))
            ok("move bar names Dest", "Dest" in str(job().get("bar")), job().get("bar"))
            s.shot(f"{tag}-move-done")
            ok("move: Undo on the bar", s.wait_for(lambda: "job-bar:undo" in tg(), secs=10), [k for k in tg() if "job" in k])
            if "job-bar:undo" in tg():
                s.click_text("job-bar:undo")
                ok("move Undo: 40 back in Src", s.wait_for(lambda: len(in_folder(src)) == 40, secs=90), len(in_folder(src)))

            step("smoke")
            show(src)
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
    args = ap.parse_args()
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
