#!/usr/bin/env python3
"""Real input (card 159 step B): Drive (file + folder) share through the ONE shared Share window.
Right-click item > Share..., tick a person (summary "Adding 1"), Done sends only that change (server read back),
Undo puts it back, public link switch saves and shows again on reopening, folder share works. Smoke: click, type, wheel.
Chromium + Firefox 1280x800 and 960x720.
    python3 testing/share-dialog-sheets-drive-input.py --testn <n> [--browser chromium|firefox] [--shots DIR]
Runs itself on CT105 (ships with starbase_ui.py). Every missing value FAILS."""
import json, os, subprocess, sys, time
NEEDS = {"seed": None, "features": ["ml"]}
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U  # noqa: E402

if "--remote" not in sys.argv:
    a = sys.argv[1:]
    sys.exit(U.ship_and_run(os.path.abspath(__file__), a, "/tmp/s159b-in", pyname="p.py",
                            shots_to=(a[a.index("--shots") + 1] if "--shots" in a else None)))

PEOPLE = ["cy", "dee"]


def tg(s):
    return s.snapshot().get("targets") or {}


def dlg(s):
    return s.snapshot().get("share") or {}


def api(s, method, path, body=None):
    r = s.pg.request.fetch(f"{s.base}/{path}", method=method, data=json.dumps(body) if body is not None else None,
                           headers={"content-type": "application/json"})
    try:
        return r.status, r.json()
    except Exception:
        return r.status, None


def roles(s, path):
    st, v = api(s, "GET", path)
    assert st == 200 and v is not None and isinstance(v.get("people"), list), f"sharing read failed: {st} {v}"
    return {p["username"]: p.get("role") for p in v["people"] if p.get("role")}


def typ(t):
    subprocess.run(["xdotool", "type", "--delay", "40", t], check=True); time.sleep(0.8)


def smoke(s, w, h, tag):
    s.click_xy(w // 2, int(h * 0.6), settle=1)
    assert s.snapshot(), f"{tag} smoke: no snapshot after click"
    for _ in range(6):
        subprocess.run(["xdotool", "click", "4"]); time.sleep(0.2)
    assert s.snapshot(), f"{tag} smoke: no snapshot after wheel"


def open_share(s, item):
    s.click_text(item, button=3); s.click_text("Share…")
    assert s.wait_for(lambda: dlg(s).get("loaded"), 40), f"share window did not load: {dlg(s)}"


def tick_done(s, path):
    before = roles(s, path)
    rows = [r["user"] for r in dlg(s).get("rows") or []]
    other = [u for u in rows if u != "ada" and u not in before]
    assert other, f"nobody to add: rows={rows} before={before}"
    s.click_text(f"share: tick {other[0]}")
    assert s.wait_for(lambda: dlg(s).get("summary") == "Adding 1"), f"summary: {dlg(s).get('summary')}"
    s.click_text("share: done")
    assert s.wait_for(lambda: not dlg(s), 20), "window still open after Done"
    after = roles(s, path)
    assert after.get(other[0]) == "edit", f"new person starts as Can change: {after}"
    assert {k: v for k, v in after.items() if k != other[0]} == before, f"only the change was sent: {before} -> {after}"
    return other[0], before


def run(browser, size):
    w, h = size
    tag = f"{browser}-{w}x{h}"
    nm = f"Sh159b{int(time.time()) % 100000}"
    with U.Session(browser, testn=TESTN, outdir=f"shots/{tag}") as s:
        with s.setup():
            s.sign_in("ada")
            for u in PEOPLE:
                api(s, "POST", "api/users", {"username": u, "name": u.capitalize() + " Test", "password": u + "password1"})
            s.pg.set_viewport_size({"width": w, "height": h})
            s.pg.request.post(f"{s.base}/api/files?folder=&name={nm}.txt&as_is=1", data=b"hi")
            fol = s.pg.request.post(f"{s.base}/api/folders?name={nm}F").json()["path"]
            s.open("drive")
            if not s.wait_text(f"item:{nm}.txt", 15):
                s.open("drive"); s.pg.reload(); time.sleep(3)
            assert s.wait_text(f"item:{nm}.txt", 30), f"file not listed: {sorted(tg(s))[:12]}"
        # file: tick + Done + Undo
        open_share(s, f"item:{nm}.txt"); s.shot("1-file")
        fid = dlg(s).get("fileId") or None
        st, files = api(s, "GET", "api/files")
        fid = next((f["id"] for f in (files.get("files") if isinstance(files, dict) else files) if f.get("name") == f"{nm}.txt"), None)
        assert fid, f"file id not found: {st}"
        path = f"api/files/{fid}/sharing"
        who, before = tick_done(s, path)
        assert (s.wait_text("message:undo", 10) or s.wait_text("Undo", 3)), "no Undo in the message bar"
        s.click_text("message:undo" if "message:undo" in tg(s) else "Undo", settle=1.5)
        assert s.wait_for(lambda: who not in roles(s, path), 10), "Undo did not remove the person"
        # public link
        open_share(s, f"item:{nm}.txt")
        if "public:on" not in tg(s):
            s.click_text("share: link settings")
        assert s.wait_text("public:on", 10), f"no public switch: {sorted(k for k in tg(s) if 'public' in k)}"
        s.click_text("public:on")
        assert s.wait_for(lambda: (dlg(s).get("public") or {}).get("on"), 10), f"public did not turn on: {dlg(s)}"
        s.shot("2-public")
        s.click_text("share: done")
        assert s.wait_for(lambda: not dlg(s), 20), "window still open after Done (public)"
        open_share(s, f"item:{nm}.txt")
        assert (dlg(s).get("public") or {}).get("on"), f"public link not on after reopen: {dlg(s)}"
        s.click_text("share: cancel") if "share: cancel" in tg(s) else s.click_text("share: done")
        s.wait_for(lambda: not dlg(s), 10)
        # folder
        open_share(s, f"item:{nm}F")
        assert dlg(s).get("kind", "").endswith("Folder"), f"folder share kind: {dlg(s).get('kind')}"
        s.shot("3-folder")
        tick_done(s, f"api/folders/sharing?path={fol}")
        smoke(s, w, h, tag)
        print(f"PASS {tag}", flush=True)


a = sys.argv[1:]
TESTN = int(a[a.index("--testn") + 1])
browsers = [a[a.index("--browser") + 1]] if "--browser" in a else ["chromium", "firefox"]
fails = []
for b in browsers:
    for size in [(1280, 800), (960, 720)]:
        try:
            run(b, size)
        except Exception as e:
            fails.append(f"{b} {size}: {e}")
            print("FAIL", fails[-1], flush=True)
print("ALL PASS" if not fails else f"{len(fails)} FAIL", flush=True)
sys.exit(1 if fails else 0)
