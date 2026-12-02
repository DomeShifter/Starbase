#!/usr/bin/env python3
"""Real-input check for PR #366 (Drive bug fixes), Chromium + Firefox, light + dark, plus a 640 px width.

  python3 testing/drive-bugs-input.py <base-url> [chromium|firefox ...]

 (a) a made-up folder address: the empty page says it doesn't exist (home.empty == "missing"),
     with no Upload / New folder.
 (b) ada shares one file with bob as viewer and one as editor: on the viewer file bob's right-click menu
     rows Rename / Move to... / Cut / Move to bin do nothing (file unchanged, API agrees) and the server
     refuses the same changes; on the editor file Move to bin works.
 (c) Share dialog with link sharing off shows no public link ("Copy public link" absent); turning it on shows it.
 Smoke: click into Drive's content, type in search, wheel-scroll; each must take effect.
"""
import json, os, sys, time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui
from starbase_ui import Session


def api(s, method, path, body=None, raw=None, ok=True):
    data = raw if raw is not None else (json.dumps(body) if body is not None else None)
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data,
                            headers={"content-type": "application/octet-stream" if raw is not None else "application/json"})
    if ok: assert r.status < 400, f"{method} {path}: {r.status} {r.text()[:200]}"
    try: return r.status, r.json()
    except Exception: return r.status, None


def to_dark(s):
    tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
    s.click_text("account:avatar", button=3)
    assert s.wait_for(lambda: tg("appearance:now"), secs=8)
    s.click_text("appearance:now"); s.key("Escape")


def run(browser, base):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond: fails.append(name)

    tag = f"bg{int(time.time())}{browser[:2]}"
    nv, ne = f"{tag}-view.txt", f"{tag}-edit.txt"
    with Session(browser, base=base, outdir=f"shots/{browser}-setup") as s:
        s.sign_in("ada")
        for n in (nv, ne):
            api(s, "POST", f"api/files?name={n}&folder=ada&as_is=1", raw="hello " + n)
        ids = {f["name"]: f["id"] for f in api(s, "GET", "api/files")[1]["files"] if tag in f["name"]}
        idv, ide = ids[nv], ids[ne]
        api(s, "POST", f"api/files/{idv}/sharing", {"people": {"bob": "view"}})
        api(s, "POST", f"api/files/{ide}/sharing", {"people": {"bob": "edit"}})
    # ---- ada: (a) missing folder, (c) Share dialog, smoke
    for dark in (False, True):
        th = "dark" if dark else "light"
        with Session(browser, base=base, outdir=f"shots/{browser}-ada-{th}") as s:
            s.sign_in("ada"); s.open("drive")
            if dark: to_dark(s)
            tg = lambda: s.snapshot("targets") or {}  # noqa: E731
            files = lambda: s.snapshot("home.files") or []  # noqa: E731
            s.hook("home:folder", path=f"ada/{tag}-nope")
            gone = s.wait_for(lambda: s.snapshot("home.empty") == "missing", secs=15)
            keys = [k for k in tg() if "upload" in k.lower() or "new folder" in k.lower()]
            ok(f"(a) {th}: made-up folder says it doesn't exist", bool(gone), s.snapshot("home.empty"))
            ok(f"(a) {th}: no Upload / New folder targets", not keys, keys)
            s.shot(f"a-missing-{th}")
            s.hook("home:folder", path="ada"); s.hook("home:refresh")
            ok(f"(a) {th}: own top folder is not 'missing'", s.wait_for(lambda: any(f["name"] == nv for f in files()), secs=15) and s.snapshot("home.view") == {"mine": "ada"}, (s.snapshot("home.view"), len(files())))  # (home.empty is not reset when a list is drawn: not compared)
            # smoke: click into content, type, wheel
            s.click_text("drive:search"); s.pg.keyboard.type(tag, delay=30); time.sleep(1.2)
            ok(f"smoke {th}: typing in search filters to this run", sorted(f["name"] for f in files()) == sorted([nv, ne]), [f["name"] for f in files()])
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(1)
            s.pg.mouse.move(700, 300); y0 = files()[0]["rect"][1]; s.pg.mouse.wheel(0, 400); time.sleep(0.8)
            ok(f"smoke {th}: wheel scrolls (or list fits)", files()[0]["rect"][1] != y0 or len(files()) < 8, y0)
            # (c) share dialog on the viewer file
            s.hook("home:folder", path="ada"); s.hook("home:refresh")
            s.wait_for(lambda: any(f["name"] == nv and f.get("rect") for f in files()), secs=15)
            r = next(f["rect"] for f in files() if f["name"] == nv)
            s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
            assert s.wait_for(lambda: any(m["label"] == "Share…" for m in s.snapshot("home.menu") or []), secs=8)
            m = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == "Share…")
            s.click_xy((m[0] + m[2]) / 2, (m[1] + m[3]) / 2)
            ok(f"(c) {th}: Share dialog opens", bool(s.wait_for(lambda: tg().get("public:on"), secs=15)), list(tg())[:12])
            time.sleep(1)
            ok(f"(c) {th}: link sharing off -> no public link", "Copy public link" not in tg(), [k for k in tg() if "ink" in k])
            s.shot(f"c-off-{th}")
            def open_share():
                s.hook("home:folder", path="ada"); s.hook("home:refresh")
                s.wait_for(lambda: any(f["name"] == nv and f.get("rect") for f in files()), secs=15)
                r = next(f["rect"] for f in files() if f["name"] == nv)
                s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
                assert s.wait_for(lambda: any(m["label"] == "Share…" for m in s.snapshot("home.menu") or []), secs=8)
                m = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == "Share…")
                s.click_xy((m[0] + m[2]) / 2, (m[1] + m[3]) / 2)
                assert s.wait_for(lambda: tg().get("public:on"), secs=15)
                time.sleep(1)
            s.click_text("public:on", settle=1.5)
            s.shot(f"c-turned-on-{th}")
            s.click_text("Done", settle=2)  # the link is made when Done is pressed
            open_share()
            ok(f"(c) {th}: turned on + Done -> the public link shows", bool(s.wait_for(lambda: "Copy public link" in tg(), secs=10)), [k for k in tg() if "ink" in k])
            s.shot(f"c-on-{th}")
            s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
            s.shot(f"c-on-{th}-640")
            ok(f"(c) {th}: at 640 px the public link is still there", "Copy public link" in tg())
            s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
            s.click_text("public:on", settle=1.5)
            s.click_text("Done", settle=2)
            open_share()
            ok(f"(c) {th}: turned off + Done -> no link again", "Copy public link" not in tg(), [k for k in tg() if "ink" in k])
            s.key("Escape", settle=0.5)
    # ---- bob: (b)
    for dark in (False, True):
        th = "dark" if dark else "light"
        with Session(browser, base=base, outdir=f"shots/{browser}-bob-{th}") as s:
            s.sign_in("bob"); s.open("drive")
            if dark: to_dark(s)
            files = lambda: s.snapshot("home.files") or []  # noqa: E731
            lst = lambda: {f["name"]: f for f in api(s, "GET", "api/files")[1]["files"] if tag in f["name"]}
            s.hook("home:shared")
            ok(f"(b) {th}: Shared with me lists both files", bool(s.wait_for(lambda: ({nv, ne} if not dark else {nv}) <= {f["name"] for f in files()}, secs=20)), [f["name"] for f in files()])

            def menu_of(name):
                s.wait_for(lambda: any(f["name"] == name and f.get("rect") for f in files()), secs=10)
                r = next(f["rect"] for f in files() if f["name"] == name)
                s.right_click_xy((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
                assert s.wait_for(lambda: any(m["label"] == "Move to bin" for m in s.snapshot("home.menu") or []), secs=8)

            def click_row(label):
                m = next(m["rect"] for m in s.snapshot("home.menu") if m["label"] == label)
                s.click_xy((m[0] + m[2]) / 2, (m[1] + m[3]) / 2, settle=1.2)

            if not dark:
                for label in ("Rename", "Move to…", "Cut", "Move to bin"):
                    menu_of(nv)
                    if label == "Rename": s.shot(f"b-viewer-menu-{th}")
                    click_row(label)
                    s.key("Escape", settle=0.5)
                    now = lst()
                    ok(f"(b) viewer: {label} does nothing", nv in now and now[nv]["id"] == idv and not (now[nv].get("trashed") or now[nv].get("deleted")), list(now))
                    s.hook("home:shared"); s.wait_for(lambda: any(f["name"] == nv for f in files()), secs=10)
                # the server refuses, too
                c1 = api(s, "POST", f"api/files/{idv}/rename?name={tag}-x.txt", ok=False)[0]
                c2 = api(s, "DELETE", f"api/files/{idv}", ok=False)[0]
                ok("(b) server refuses viewer rename + bin", c1 in (403, 404) and c2 in (403, 404), (c1, c2))
                ok("(b) viewer file unchanged after refusals", nv in lst())
                # editor: Move to bin works (cut/rename rows are enabled too: menu rows exist)
                menu_of(ne); s.shot("b-editor-menu-light")
                click_row("Move to bin")
                ok("(b) editor: Move to bin works", bool(s.wait_for(lambda: ne not in lst(), secs=10)), list(lst()))
            else:
                menu_of(nv); s.shot(f"b-viewer-menu-{th}")
                s.key("Escape", settle=0.5)
                s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
                s.hook("home:shared"); s.wait_for(lambda: any(f["name"] == nv and f.get("rect") for f in files()), secs=10)
                menu_of(nv); s.shot("b-viewer-menu-dark-640")
                ok("(b) 640 px: viewer menu still lists the change rows", any(m["label"] == "Move to bin" for m in s.snapshot("home.menu")))
    with Session(browser, base=base, outdir=f"shots/{browser}-clean") as s:  # tidy up
        s.sign_in("ada")
        for i in (idv, ide): api(s, "DELETE", f"api/files/{i}", ok=False)
    return not fails


if __name__ == "__main__":
    a = sys.argv[1:]
    if "--remote" not in a:
        sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/drive-bugs", pyname="t.py",
                                          shots_to=os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/arbugsv"))))
    a.remove("--remote")
    base, browsers = a[0], a[1:] or ["chromium", "firefox"]
    allok = True
    for br in browsers:
        try: r = run(br, base)
        except Exception as e:
            print(f"{br}: ERROR {e!r}"); r = False
        print(f"{br}: {'PASS' if r else 'FAIL'}"); allok &= r
    sys.exit(0 if allok else 1)
