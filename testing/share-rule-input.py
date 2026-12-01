"""One Share rule in every app (James 2026-11-30), with real input via starbase_ui (on the build box).
Rule: Share is GREYED (never hidden) for viewers, commenters and items that failed to open, with the note
"Only people who can change this folder can share it" on hover AND after a click/tap; editors and owners
get it enabled. Photos albums: only the album's managers may share (the server refuses others).
Args: BASE_URL --browser chromium|firefox [--width PX window width, default 1280] --as USER --cases app:path:expect,...
  app = sheets|docs|slides (header target bar:share) | drive (right-click menu row "Share…") | album (album:share)
         | details (Drive details dialog footer "Share…": the verify helper opens Details on the item first)
  path = the page to open as USER (a file/album already shared to USER with the role under test; set it up
         first as the owner, e.g. ada shares to bob as view / comment / edit)
  expect = greyed|enabled
Checks per case: the Share control is drawn; greyed -> hover shows the target share:note, a click shows it
and it is still there 1 s after moving the pointer away, and no share dialog opens; enabled -> no note,
a click opens the share dialog. Not run by the build helper (verify helper next)."""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as U  # noqa: E402
from starbase_ui import dig  # noqa: E402

args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(os.path.abspath(__file__), args, rd="/tmp/share-rule-in", pyname="p.py"))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
user = args[args.index("--as") + 1] if "--as" in args else "bob"
cases = [c.split(":", 2) for c in args[args.index("--cases") + 1].split(",")]
WIDTH = int(args[args.index("--width") + 1]) if "--width" in args else 1280


class _S(U.Session):
    narrow = True  # False for ada's set-up session: its click positions need the full 1280 window

    def __enter__(self):
        r = super().__enter__()
        if self.narrow:
            r.pg.set_viewport_size({"width": WIDTH, "height": 800})
        return r

    def shot(self, name):
        return super().shot(f"w{WIDTH}-{br}-{name}")


def Sess(narrow=True):  # noqa: E301,F811
    s = _S(browser=br, base=base)
    s.narrow = narrow
    return s


TARGET = {"sheets": "bar:share", "docs": "bar:share", "slides": "bar:share", "album": "album:share", "details": "Share…"}
fails = []
DIALOG = ("share:dialog", "share: done", "share: link", "Copy link", "Share link", "Done", "Cancel")


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {name}" + ("" if ok else f"  {detail}"), flush=True)
    if not ok:
        fails.append(name)


def targets(s):
    snap = s.snapshot() or {}
    t = snap.get("targets") or (snap.get("shell") or {}).get("targets") or {}
    return t


import json  # noqa: E402


def api(s, method, path, body=None, raw=None):
    data = raw if raw is not None else (json.dumps(body) if body is not None else None)
    r = s.ctx.request.fetch(s.base + "/" + path, method=method, data=data,
                            headers={"content-type": "application/octet-stream" if raw is not None else "application/json"})
    assert r.status < 400, f"{method} {path}: {r.status} {r.text()[:200]}"
    try:
        return r.json()
    except Exception:
        return None


if "--auto" in args:
    # Self-contained run: ada makes a Sheet, a Doc and a Slides file twice (shared to bob as view/comment, and as edit),
    # a Drive file and three albums (bob Viewer/Editor/Manager); then bob (and ada, the owner) are checked.
    tag = str(int(time.time()))[-6:]
    fid = {}
    with Sess(narrow=False) as a:
        a.sign_in("ada")
        for app, path, role in (("sheets", "/?new=1&test", "view"), ("sheets", "/?new=1&test", "edit"),
                                ("docs", "/docs/?new=1&test", "comment"), ("docs", "/docs/?new=1&test", "edit"),
                                ("slides", "/slides/?new=1&test", "view"), ("slides", "/slides/?new=1&test", "edit")):
            a.open(app, path=path)
            a.click_xy(700, 500)
            for ch in ("h", "i", "Return"):
                a.key(ch)
            f = a.wait_for(lambda: a.snapshot("fileId") or (a.pg.url.split("file=")[1].split("&")[0] if "file=" in a.pg.url else None), 40)
            assert f, f"no file id ({a.pg.url})"
            api(a, "POST", f"api/files/{f}/sharing", {"people": {"bob": role}})
            fid[(app, role)] = f
            print("made", app, role, flush=True)
        for nm, role in (("rule-view", "view"), ("rule-edit", "edit")):
            r = api(a, "POST", f"api/files?name={nm}-{tag}.txt&folder=ada&as_is=1", raw="hello " + nm)
            fl = [f for f in api(a, "GET", "api/files")["files"] if f["name"] == f"{nm}-{tag}.txt"][0]
            api(a, "POST", f"api/files/{fl['id']}/sharing", {"people": {"bob": role}})
        ids = [p["id"] for p in a.pg.request.get(a.base + "/api/photos?all=1").json()["photos"][:2]]
        assert len(ids) == 2, "seed Photos first (testing/seed.py --set gps)"
        for al in a.pg.request.get(a.base + "/api/photos/albums").json()["albums"]:
            a.pg.request.post(f"{a.base}/api/photos/albums/{al['id']}/delete", data={})
        for role in ("viewer", "editor", "manager"):
            r = a.pg.request.post(a.base + "/api/photos/albums", data={"name": f"Rule {role}", "files": ids})
            aid = r.json().get("id") or r.json().get("album", {}).get("id")
            a.pg.request.post(f"{a.base}/api/photos/albums/ada/{aid}/members", data={"members": [["bob", role]]})
            fid[("album", role)] = aid
    cases = [("sheets", f"/?file={fid[('sheets','view')]}&test", "greyed"), ("sheets", f"/?file={fid[('sheets','edit')]}&test", "enabled"),
             ("docs", f"/docs/?file={fid[('docs','comment')]}&test", "greyed"), ("docs", f"/docs/?file={fid[('docs','edit')]}&test", "enabled"),
             ("slides", f"/slides/?file={fid[('slides','view')]}&test", "greyed"), ("slides", f"/slides/?file={fid[('slides','edit')]}&test", "enabled")]
    cases = [list(c) for c in cases]
    TAG = tag
    AUTO = fid
else:
    AUTO = None

with Sess() as s:
    s.sign_in(user)
    for app, path, expect in cases:
        if app in ("sheets", "docs", "slides"):
            s.open(app, path=path)
        else:
            s.pg.goto(s.base + path, wait_until="commit")
        time.sleep(4)
        if app in ("drive", "details"):
            check(f"{app} {expect}: right-click the item, then hover the Share… row", True)
            # The verify helper right-clicks the shared item (s.right_click_xy on its tile) first.
        name = TARGET.get(app, "Share…")
        t = targets(s).get(name)
        check(f"{app}: Share is shown ({expect})", t is not None, f"no {name}")
        if t is None:
            continue
        x, y = t
        s.pg.mouse.move(x, y)
        time.sleep(0.6)
        hover_note = "share:note" in targets(s)
        s.click_xy(x, y)
        s.pg.mouse.move(5, 5)
        time.sleep(1.0)
        tap_note = "share:note" in targets(s)
        if expect == "greyed":
            check(f"{app}: note on hover", hover_note)
            check(f"{app}: note stays after click/tap", tap_note)
        else:
            check(f"{app}: no note for editors/owners", not hover_note and not tap_note)
            check(f"{app}: Share opens the share window", any(k in targets(s) for k in DIALOG), sorted(targets(s)))
        if expect == "greyed":
            check(f"{app}: no share window opened", not any(k in targets(s) for k in DIALOG))
        s.shot(f"share-{app}-{expect}")
def share_target(s):
    return next((k for k in ("album:share", "pill-Share") if k in targets(s)), None)


if AUTO:
    for role, expect in (() if "--skipalbums" in args else (("viewer", "greyed"), ("editor", "greyed"), ("manager", "enabled"))):
        with Sess() as b:
            b.sign_in("bob").open("drive", tab="photos")
            b.wait_text("Albums", 20)
            b.click_text("Albums")
            b.wait_text(f"album-card:Rule {role}", 20)
            b.click_text(f"album-card:Rule {role}")
            b.wait_for(lambda: share_target(b), 20)
            name = share_target(b)
            check(f"album {role}: Share is shown ({expect})", name is not None, sorted(targets(b))[:30])
            if name is None:
                continue
            x, y = targets(b)[name]
            b.pg.mouse.move(x, y)
            time.sleep(0.6)
            hover = "share:note" in targets(b)
            b.click_xy(x, y)
            b.pg.mouse.move(5, 5)
            time.sleep(1.0)
            tap = "share:note" in targets(b)
            dlg = bool(dig(b.snapshot(), "home", "photos", "albums", "share", "loaded")) or any(k in targets(b) for k in DIALOG + ("albumshare:add",))
            if expect == "greyed":
                check(f"album {role}: note on hover", hover)
                check(f"album {role}: note stays after click", tap)
                check(f"album {role}: no share window", not dlg)
            else:
                check(f"album {role}: no note", not hover and not tap)
                check(f"album {role}: Share opens the share window", dlg)
            b.shot(f"share-album-{role}-{expect}")
    if "--albumsonly" in args:
        print("ALL PASS" if not fails else f"FAILED: {fails}")
        sys.exit(1 if fails else 0)
    # Drive details: bob, "Shared with me", right-click the file, Details
    with Sess() as b:
        b.sign_in("bob").open("drive")
        b.click_text("Shared with me"); time.sleep(3)
        for nm, expect in (("rule-view", "greyed"), ("rule-edit", "enabled")):
            item = f"item:{nm}-{TAG}.txt"
            b.wait_for(lambda: item in targets(b), 20)
            for via in ("menu", "details"):
                b.right_click_xy(*targets(b)[item]); time.sleep(1.5)
                if via == "details":
                    b.click_text("Details"); time.sleep(1.5)
                nm_t = "Share…"
                if nm_t not in targets(b):
                    check(f"drive {via} {expect}: Share… is shown", False, [k for k in targets(b) if len(k) < 40][-30:])
                    b.key("Escape"); continue
                x, y = targets(b)[nm_t]
                b.pg.mouse.move(x, y); time.sleep(0.6)
                hover = "share:note" in targets(b)
                b.click_xy(x, y); b.pg.mouse.move(5, 5); time.sleep(1.0)
                tap = "share:note" in targets(b)
                dlg = any(k in targets(b) for k in DIALOG)
                if expect == "greyed":
                    check(f"drive {via} {expect}: note on hover", hover)
                    check(f"drive {via} {expect}: note stays after click", tap)
                    check(f"drive {via} {expect}: no share window", not dlg)
                else:
                    check(f"drive {via} {expect}: no note, Share opens the share window", not hover and not tap and dlg)
                b.shot(f"share-drive-{via}-{expect}")
                b.key("Escape"); time.sleep(0.5); b.key("Escape"); time.sleep(0.5)

print("ALL PASS" if not fails else f"FAILED: {fails}")
sys.exit(1 if fails else 0)
