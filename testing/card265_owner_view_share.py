#!/usr/bin/env python3
# Last updated: 2026-12-05T11:42:32Z
"""Card 265: the server owner (ada on test servers) gets the share's role for what someone shared with them.
bob shares a folder view-only with ada: ada sees it in Shared with me; Bin and Move are refused ("You can only view
that."); bob's file is untouched; ada can still open an unshared file of bob's (Everyone's files). Plus the smoke
check (click into the list, wheel-scroll), Chromium and Firefox at 1280.
    card265_owner_view_share.py --testn N
Every check that finds no data FAILS (no silent passes). Exit 1 on any FAIL."""
import argparse
import faulthandler
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

def log(line):
    """Print and also append to shots/progress.log: ship_and_run pipes our output through grep, which holds it back
    until the run ends, so tail this file on CT105 to watch a live run."""
    print(line, flush=True)
    try:
        with open("shots/progress.log", "a") as f:
            f.write(line + "\n")
    except OSError:
        pass


FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""
VIEW = "bob/C265View"
OPEN = "bob/C265Open"
VIEW_ONLY = "You can view only: ask the owner to change this."
MSG = "You can only view that."


def check(browser, testn):
    res = []

    def ok(name, cond, detail=""):
        res.append(bool(cond)); log(f"{'PASS' if cond else 'FAIL'} [{browser}] {name} {'' if cond else detail}")

    t0 = time.time()

    def step(msg):
        faulthandler.dump_traceback_later(120, exit=True, file=STACKS)
        log(f"  [{browser} {time.time() - t0:6.1f}s] {msg}")

    step("start browser")
    with Session(browser, testn=testn) as s:
        enc = lambda p: p.replace("/", "%2F")  # noqa: E731
        step("bob sets up his folders (his own sign-in)")
        bob = s.b.new_context().request
        hj = {"Content-Type": "application/json"}
        r = bob.post(s.base + "/api/login", data=json.dumps({"username": "bob", "password": "bobspassword"}), headers=hj)
        assert r.ok, ("bob login", r.status, r.text())
        for path in (VIEW, OPEN):
            bob.delete(f"{s.base}/api/folders?path={enc(path)}")
            r = bob.post(f"{s.base}/api/folders?path=bob&name={path.split('/')[1]}")
            assert r.status < 300, ("bob folder", path, r.status, r.text())
        r = bob.post(f"{s.base}/api/files?folder={enc(VIEW)}&name=view265.txt&as_is=1", data=b"bob's view file")
        assert r.ok, ("upload", r.status, r.text()); view_id = r.json()["id"]
        r = bob.post(f"{s.base}/api/files?folder={enc(OPEN)}&name=open265.txt&as_is=1", data=b"bob's open file")
        assert r.ok, ("upload", r.status, r.text()); open_id = r.json()["id"]
        r = bob.post(f"{s.base}/api/folders/sharing?path={enc(VIEW)}", data=json.dumps({"people": {"ada": "view"}}), headers=hj)
        assert r.ok, ("share", r.status, r.text())

        step(f"sign in ada at {s.base}")
        s.sign_in("ada")
        s.open("drive")
        s.pg.set_default_timeout(20000)

        def call(*a):
            return s.pg.evaluate("([f, a]) => Promise.race([(eval(f))(a), new Promise((_, no) => setTimeout(() => no(new Error('api timeout ' + a[1])), 20000))])", [FETCH, list(a)])
        files = lambda: s.snapshot("home.files") or []  # noqa: E731
        folders = lambda: [x for f in s.snapshot("home.folders") or [] for x in (f["path"], f["name"])]  # noqa: E731
        labels = lambda: [m["label"] for m in s.snapshot("home.menu") or []]  # noqa: E731
        bob_has = lambda: bob.get(f"{s.base}/api/files/{view_id}").status == 200 and bob.get(f"{s.base}/api/files/{view_id}").text() == "bob's view file"  # noqa: E731

        def show(folder):
            s.hook("home:folder", path=folder); s.hook("home:refresh")

        def right_click_file(name, folder):
            show(folder)
            assert s.wait_for(lambda: any(f["name"] == name and f.get("rect") for f in files()), secs=10), (name, files())
            r = next(f["rect"] for f in files() if f["name"] == name)
            s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            s.wait_for(lambda: labels(), secs=6)

        def menu(label):
            r = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == label)
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)

        step("Shared with me")
        s.click_text("Shared with me")
        ok("Shared with me lists bob's folder", s.wait_for(lambda: VIEW in folders() or "C265View" in folders(), secs=10), (s.snapshot("home.view"), folders()))
        s.shot(f"{browser}-shared-with-me")

        step("Bin by the menu")
        right_click_file("view265.txt", VIEW)
        got = labels()
        ok("menu lists Move to bin", "Move to bin" in got, got)
        # The menu is canvas text, so read it as pixels: darkest pixel of a clip (ink: dark = enabled text, pale = greyed).
        def ink(clip):
            vp = s.pg.viewport_size or {"width": 1280, "height": 800}
            clip = (max(clip[0], 0), max(clip[1], 0), min(clip[2], vp["width"]), min(clip[3], vp["height"]))
            if clip[2] - clip[0] < 1 or clip[3] - clip[1] < 1:
                log(f"ink clip empty {clip} viewport {vp}"); return 255
            import io
            from PIL import Image
            im = Image.open(io.BytesIO(s.pg.screenshot(clip={"x": clip[0], "y": clip[1], "width": clip[2] - clip[0], "height": clip[3] - clip[1]}))).convert("L")
            return im.getextrema()[0]
        s.key("Escape")
        # The right-click menu is taller than the window, so its rows are off screen: use the selection bar's
        # Move to bin button (same can_edit rule) and read it as pixels (canvas): grey = disabled.
        def bin_button():
            tg = s.snapshot().get("targets") or {}
            return tg.get("drive:head:sel:bin")
        def select(name, folder):
            show(folder)
            assert s.wait_for(lambda: any(f["name"] == name and f.get("rect") for f in files()), secs=10), (name, files())
            r = next(f["rect"] for f in files() if f["name"] == name)
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            s.wait_for(bin_button, secs=6); time.sleep(0.8)
        select("view265.txt", VIEW)
        pos = bin_button()
        log(f"targets {[x for x in (s.snapshot().get('targets') or {}) if 'in' in x.lower()][:12]} bin button {pos}")
        ok("selection bar has Move to bin", pos, pos)
        view_ink = ink((pos[0] - 40, pos[1] - 10, pos[0] + 40, pos[1] + 10)) if pos else 255
        log(f"view-only: Move to bin button ink {view_ink}")
        if pos:
            s.click_xy(pos[0], pos[1]); time.sleep(1.0)
        s.shot(f"{browser}-bin-refused")
        ok("file still listed after the Bin click", s.wait_for(lambda: any(f["name"] == "view265.txt" for f in files()), secs=5), files())
        ok("bob's file untouched after Bin", bob_has())

        step("Move by the menu")
        right_click_file("view265.txt", VIEW)
        got = labels()
        if "Move to…" in got:
            menu("Move to…")
            mv = lambda: s.snapshot("home.move_to") or {}  # noqa: E731
            ok("Move picker refuses a view-only file", s.wait_for(lambda: not mv() or MSG in str(mv()) or MSG in str((str(s.snapshot("snackbar")) + str(s.snapshot("message_bar"))) or ""), secs=8), mv())
            s.key("Escape")
        else:
            ok("menu offers no Move (view-only)", got, got)
            s.key("Escape")
        st, j = call("POST", f"api/files/{view_id}/move?folder=ada", None)
        ok("API Move refused", st == 403, (st, j))
        st, j = call("DELETE", f"api/files/{view_id}", None)
        ok("API Bin refused with the usual message", st == 403 and (j or {}).get("error") == MSG, (st, j))
        st, j = call("POST", "api/files/batch", {"op": "bin", "ids": [view_id]})
        ok("batch Bin accepted as a job", st == 202, (st, j))
        if st == 202:
            job = j["job"]
            for _ in range(50):
                st2, stat = call("GET", f"api/files/batch/{job}", None)
                if (stat or {}).get("state") != "running":
                    break
                time.sleep(0.2)
            ok("batch Bin refused with the usual message", MSG in json.dumps(stat), stat)
        ok("bob's file untouched after everything", bob_has())
        st = s.pg.request.get(f"{s.base}/api/files/{view_id}").status
        ok("ada can still open the view-only file", st == 200, st)

        step("Everyone's files: unshared file still opens")
        show(OPEN)
        ok("bob's unshared file is listed", s.wait_for(lambda: any(f["name"] == "open265.txt" for f in files()), secs=10), files())
        r = s.pg.request.get(f"{s.base}/api/files/{open_id}")
        ok("ada opens bob's unshared file", r.status == 200 and r.text() == "bob's open file", r.status)
        right_click_file("open265.txt", OPEN)
        ok("owner menu still offers Move to bin there", "Move to bin" in labels(), labels())
        select("open265.txt", OPEN)
        opos = bin_button()
        open_ink = ink((opos[0] - 40, opos[1] - 10, opos[0] + 40, opos[1] + 10)) if opos else 255
        log(f"owner: Move to bin button ink {open_ink}")
        ok("Move to bin is disabled (greyed) for the view-only file, enabled for the owner's", view_ink >= open_ink + 40, (view_ink, open_ink))
        s.key("Escape")

        step("smoke: click a row, wheel-scroll")
        fr = [f for f in files() if f.get("rect")]
        ok("smoke: list has rows", fr, files())
        if fr:
            r = fr[0]["rect"]
            s.click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            s.pg.mouse.move(640, 450); s.pg.mouse.wheel(0, 400); time.sleep(0.5)
            ok("smoke: app alive after click + wheel", s.snapshot("home") is not None)
        s.shot(f"{browser}-everyone-open")

        step("clean up")
        for path in (VIEW, OPEN):
            bob.delete(f"{s.base}/api/folders?path={enc(path)}")
        step("close browser")
    faulthandler.cancel_dump_traceback_later()
    return all(res) and bool(res)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card265-owner-view-share"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card265", env="set -o pipefail &&", shots_to=shots))
    Path("shots").mkdir(exist_ok=True); Path("shots/progress.log").write_text("")
    STACKS = open("shots/stacks.log", "w")
    ok = []
    for b in ("chromium", "firefox"):
        try:
            ok.append(check(b, args.testn))
        except Exception as e:  # noqa: BLE001
            log(f"FAIL [{b}] exception: {e!r}"); ok.append(False)
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
