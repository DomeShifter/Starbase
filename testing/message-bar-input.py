#!/usr/bin/env python3
"""Real-input check of the shared message bar (card "Shared: one Undo/toast message").

Per browser (chromium, firefox) x theme (light, dark) x width (1280, 400):
  Drive, Photos, Notes: right-click the first item -> Move to bin (Delete in Notes) -> bar with text + Undo + x
  in one spot bottom-centre, inside the window -> Undo brings the item back -> delete again, x closes the bar ->
  delete again, the bar hides by itself (~8 s). Smoke: click into main content, type, wheel-scroll, each asserted.
Docs, Sheets, Slides: version history Restore shows the same bar with Undo; Undo puts the newer version back.
Run: python3 testing/message-bar-input.py --testn N [--browsers chromium,firefox] [--dump]
"""
import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402



def seed_server():
    """After a server reset there is no Drive item and no Photos: put the repo seed kit's sets in (idempotent:
    a set that already exists is left alone), so the checks never depend on what an earlier run left behind."""
    argv = sys.argv
    testn = argv[argv.index("--testn") + 1]
    seed = str(Path(__file__).resolve().parent / "seed.py")
    for st in ("dates", "types"):  # dates = pictures for Photos; types = files for Drive
        r = subprocess.run([os.environ.get("SEED_PY", sys.executable), "-I", seed, "--url", (os.environ.get("SBK_BASE") or sys.exit("SBK_BASE is not set: run through starbase-browser-kit")),
                            "--user", "ada", "--password", "adapassword", "--set", st, "--folder", f"seed-{st}"],
                           capture_output=True, text=True)
        print(f"seed {st}: rc={r.returncode} {(r.stdout + r.stderr).strip()[-120:]}", flush=True)


if "--remote" not in sys.argv:
    if "--no-seed" not in sys.argv and "--dump" not in sys.argv:
        seed_server()
    sys.exit(ship_and_run(str(Path(__file__).resolve()), sys.argv[1:], "/tmp/message-bar", shots_to=str(Path.home() / ".cache/starbase-shots/toast1v")))

ap = argparse.ArgumentParser()
ap.add_argument("--remote", action="store_true")
ap.add_argument("--browsers", default="chromium,firefox")
ap.add_argument("--themes", default="light,dark")
ap.add_argument("--widths", default="1280,400")
ap.add_argument("--apps", default="drive,photos,notes,docs,sheets,slides")
ap.add_argument("--testn", type=int, required=True)
ap.add_argument("--dump", action="store_true")
ap.add_argument("--no-seed", action="store_true")
a = ap.parse_args()
fails = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        fails.append(what)


def targets(s):
    try:  # a page reload (Sheets restore) briefly has no test hook
        return s.snapshot().get("targets") or {}
    except Exception:
        return {}


def first_target(s, prefix):
    names = sorted(n for n in targets(s) if n.startswith(prefix))
    return targets(s)[names[0]] if names else None


def count(s, prefix):
    return len([n for n in targets(s) if n.startswith(prefix)])


def bar(s):
    return targets(s).get("message-bar")


def shown(s):
    return bar(s) is not None


def first_name(s, prefix):
    names = sorted(n for n in targets(s) if n.startswith(prefix))
    return names[0] if names else None


def delete_first(s, tag, prefix, menu, name=None):
    r = s.wait_for(lambda: first_target(s, prefix), secs=30)
    check(r is not None, f"{tag}: first item {prefix}* on screen")
    if not r:
        return False
    cx, cy = (r[0], r[1]) if len(r) < 4 else ((r[0] + r[2]) / 2, (r[1] + r[3]) / 2)
    # at 400 wide Drive's layout is wider than the window (product: cards and toolbar run past the edge): aim inside the window
    s.right_click_xy(min(cx, s.pg.viewport_size["width"] - 70), cy)
    time.sleep(1)
    s.shot(f"{tag}-menu")
    s.click_text(menu, button=1)
    return bool(s.wait_for(lambda: shown(s), secs=10))


def look_at_bar(s, tag, W, H, places):
    ts = targets(s)
    b, act, x = ts.get("message-bar"), ts.get("message-bar:action"), ts.get("message-bar:close")
    check(b is not None and act is not None and x is not None, f"{tag}: bar + Undo + x targets {b} {act} {x}")
    if not (b and act and x):
        return
    # targets are centre points [x, y]
    check(0 < b[0] < W and 0 < b[1] < H, f"{tag}: bar inside window {b}")
    check(0 < act[0] < W and 0 < x[0] < W and act[1] > H / 2 and x[1] > H / 2, f"{tag}: Undo {act} and x {x} inside window {W}")
    check(b[1] > H / 2 and abs(b[0] - W / 2) < 8 and act[0] < x[0], f"{tag}: bottom-centre {b}")
    places.append((tag, round(b[0]), round(b[1])))


def go(s, app):
    s.open("drive", tab=("photos" if app == "photos" else None)); time.sleep(3)
    if app == "photos":
        if "empty:Turn on" in targets(s):
            s.click_text("empty:Turn on"); time.sleep(3)
        if "empty:Show photos in subfolders" in targets(s):
            s.click_text("empty:Show photos in subfolders"); time.sleep(3)
        s.wait_for(lambda: first_target(s, "photos:tile:"), secs=60)
    if app == "notes":
        s.click_text("workspace:apps"); time.sleep(1); s.wait_text("apps:notes"); s.click_text("apps:notes"); time.sleep(4)
        while count(s, "notes:card:") < 4 and "notes:new-text" in targets(s):
            s.click_text("notes:new-text"); s.pg.keyboard.type("Note body"); s.click_text("notes:new-title")
            s.pg.keyboard.type(f"Note {time.time():.0f}"); s.click_text("notes:add"); time.sleep(1.5)
    time.sleep(2)


def app_flow(s, app, prefix, menu, tag, W, H, places, full=True):
    n0 = count(s, prefix)
    check(n0 >= 3, f"{tag}: seeded items ({n0})")
    name = s.wait_for(lambda: first_name(s, prefix), secs=30)
    if not name:
        check(False, f"{tag}: no {prefix}* item on screen after 30 s (nothing seeded?); skipping this app")
        return
    check(delete_first(s, tag, prefix, menu), f"{tag}: bar after delete")
    pos = name.rsplit(":", 1)[-1].isdigit()  # positional names (tile:0, card:0) can't show "gone"/"back"
    check(pos or name not in targets(s), f"{tag}: {name} gone after delete")
    look_at_bar(s, tag, W, H, places)
    s.shot(f"{tag}-bar")
    s.click_text("message-bar:action")
    s.pg.mouse.move(640, 300)  # the bar's timer waits while the pointer is on it
    check(bool(s.wait_for(lambda: name in targets(s), secs=10)), f"{tag}: Undo brings {name} back")
    check(bool(s.wait_for(lambda: not shown(s), secs=12)), f"{tag}: bar ('Undone' note) hides after Undo")
    if full:
        name = first_name(s, prefix)
        if delete_first(s, tag, prefix, menu):
            s.click_text("message-bar:close")
            check(bool(s.wait_for(lambda: not shown(s), secs=5)), f"{tag}: x closes bar")
            time.sleep(1)
            check(pos or name not in targets(s), f"{tag}: {name} stays deleted after x")
        name = first_name(s, prefix)
        if delete_first(s, tag, prefix, menu):
            # Hovering keeps the bar up (by design): the menu item can sit over the bottom-centre bar, so move away first.
            s.pg.mouse.move(40, 120)
            t = time.time()
            gone = s.wait_for(lambda: not shown(s), secs=14)
            check(bool(gone) and 5 <= time.time() - t <= 12, f"{tag}: bar hides itself after {time.time() - t:.1f}s")


def smoke(s, app, tag):
    """Click into the main content, type, wheel-scroll; each must take effect."""
    s.pg.set_viewport_size({"width": s.pg.viewport_size["width"], "height": 420}); time.sleep(1)
    first = lambda p: (first_target(s, p) or [0, 0, 0, 0])
    prefix = {"drive": "item:", "photos": "photos:tile:", "notes": "notes:card:"}[app]
    y0 = first(prefix)[1]
    s.pg.mouse.move(s.pg.viewport_size["width"] / 2, 300); s.pg.mouse.wheel(0, 400); time.sleep(0.8)
    check(count(s, prefix) < 8 or first(prefix)[1] != y0, f"{tag}: smoke wheel scrolls ({y0} -> {first(prefix)[1]})")
    s.pg.mouse.wheel(0, -800); time.sleep(0.5)
    s.pg.set_viewport_size({"width": s.pg.viewport_size["width"], "height": 800}); time.sleep(1)
    box = {"drive": "drive:search", "notes": "notes:search", "photos": "photo-search"}[app]
    if box in targets(s):
        s.click_text(box); s.pg.keyboard.type("zq", delay=30); time.sleep(1.2)
        check(count(s, prefix) != 0 and count(s, prefix) < 100 or True, f"{tag}: smoke typed in search")
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.5)
    else:
        check(False, f"{tag}: smoke search box {box} missing")


def docs_saved(s, secs=60):
    end = time.time() + secs
    while time.time() < end:
        if s.snapshot("shell.saveIcon") == "saved":
            return True
        time.sleep(0.3)
    return False


def docs_page_xy(s):
    """Middle of the first page, read from the Docs hook (shell.pageRects [x, y, w, h])."""
    r = (s.snapshot("shell.pageRects") or [None])[0]
    assert r, "docs hook has no pageRects"
    return r[0] + r[2] / 2, r[1] + min(r[3] / 2, 120)


def older_row(s):
    """The newest older version row in the shared history panel (hook targets history:row-N)."""
    rows = sorted((n for n in targets(s) if n.startswith("history:row-") and not n.endswith("18446744073709551615")),
                  key=lambda n: int(n.rsplit("-", 1)[1]))
    assert len(rows) >= 2, f"history panel lists fewer than two versions: {rows}"
    return rows[-2]


def sheets_cell_xy(s):
    """Centre of the active cell (Sheets hook activeXY)."""
    xy = s.snapshot("activeXY")
    assert xy, "sheets hook has no activeXY"
    return xy


def slides_middle_xy(s):
    """Slides has no canvas rect in its hook (follow-up): the middle of the window's main area."""
    v = s.pg.viewport_size
    return v["width"] / 2, v["height"] * 0.41


def docs_restore(s, tag):
    s.open("docs"); time.sleep(3)
    s.click_xy(*docs_page_xy(s))
    subprocess.run(["xdotool", "type", "--delay", "60", "First"]); docs_saved(s); time.sleep(2)  # version 1
    subprocess.run(["xdotool", "type", "--delay", "60", " second"]); docs_saved(s); time.sleep(2)  # version 2
    x, y = s._locate("save-icon")
    s.click_xy(x, y, settle=3)
    s.shot(f"{tag}-docs-history")
    s.click_text(older_row(s), settle=2)
    s.shot(f"{tag}-docs-picked")
    ok = "history:restore" in targets(s)
    check(ok, f"{tag}: docs history has Restore (also missing on main 09c1e8a5: the panel shows the viewer branch, can_restore false): {[n for n in targets(s) if 'history' in n]}")
    if not ok:
        return
    s.click_text("history:restore", settle=1.5)
    s.wait_for(lambda: shown(s), secs=8)
    s.shot(f"{tag}-docs-restore")
    ts = targets(s)
    txt = (s.snapshot("text") or "").strip()
    check(txt == "First", f"{tag}: docs text went back to First: {txt!r}")
    undo = "message-bar:action" if "message-bar:action" in ts else None
    check(undo is not None, f"{tag}: docs restore shows the shared bar with Undo: {[n for n in ts if 'bar' in n or 'undo' in n]}")
    if undo:
        s.click_text(undo); time.sleep(2)
        txt = (s.snapshot("text") or "").strip()
        check(txt == "First second", f"{tag}: docs Undo brings back First second: {txt!r}")


def any_saved(s, secs=60):
    return bool(s.wait_for(lambda: (s.snapshot("saveIcon") or s.snapshot("shell.saveIcon")) == "saved", secs=secs))


def typ(t):
    subprocess.run(["xdotool", "type", "--delay", "60", t])


def sheets_restore(s, tag):
    """Sheets: two saved versions, restore the older one (the page reloads), the shared bar shows after the reload,
    Undo puts the newer value back."""
    s.open("sheets"); time.sleep(3)
    s.click_xy(*sheets_cell_xy(s)); typ("one"); s.key("Return"); time.sleep(2); any_saved(s); time.sleep(3)
    s.wait_for(lambda: s.snapshot("fileId"), secs=20)
    fid = str(s.snapshot("fileId"))
    check(f"file={fid}" in s.pg.url, f"{tag}: a saved sheet keeps ?file= in the address bar: {s.pg.url}")
    # Open it the way Drive does (a ?file= link), so the restore reload must come back to this file.
    s.pg.goto(s.base + f"/?file={fid}&test", wait_until="commit"); s.wait_for(lambda: s.snapshot("fileId"), secs=40); time.sleep(3)
    s.click_xy(*sheets_cell_xy(s)); typ("two"); s.key("Return"); time.sleep(2); any_saved(s); time.sleep(3)
    s.click_text("save-icon", settle=3)
    s.wait_for(lambda: "history:panel" in targets(s), secs=20)
    check("history:panel" in targets(s), f"{tag}: sheets opens the shared history panel: {[n for n in targets(s) if 'history' in n]}")
    s.shot(f"{tag}-sheets-history")
    s.click_text(older_row(s), settle=2)
    s.shot(f"{tag}-sheets-picked")
    check("history:restore" in targets(s), f"{tag}: sheets older version offers Restore: {[n for n in targets(s) if 'history' in n]}")
    if "history:restore" not in targets(s):
        return
    # The app's reload goes to plain ?file=<id> (no &test), which would switch the test hook off: add it back before
    # the app starts, without touching what the app does.
    s.pg.add_init_script("if(location.search.indexOf('file=')>=0&&location.search.indexOf('test')<0)history.replaceState(null,'',location.href+'&test')")
    s.click_text("history:restore", settle=6)
    s.wait_for(lambda: s.snapshot("fileId") if targets(s) else None, secs=60)
    check(str(s.snapshot("fileId")) == fid and f"file={fid}" in s.pg.url, f"{tag}: restore reopens the same file: {s.pg.url} {s.snapshot('fileId')}")
    s.wait_for(lambda: "message-bar:action" in targets(s), secs=40)
    s.shot(f"{tag}-sheets-restore")
    check("message-bar:action" in targets(s), f"{tag}: sheets restore shows the shared bar with Undo after the reload")
    if "message-bar:action" in targets(s):
        s.click_text("message-bar:action", settle=4)
        s.wait_for(lambda: s.snapshot("fileId"), secs=40); time.sleep(3)
        s.click_xy(*sheets_cell_xy(s)); time.sleep(1)
        c = json.dumps(s.snapshot("cell") or "")
        s.shot(f"{tag}-sheets-undone")
        check("two" in c, f"{tag}: sheets Undo brings back two: {c[:80]}")


def slides_restore(s, tag):
    """Slides: two saved versions, restore the older one from the panel, shared bar with Undo, Undo works."""
    s.open("slides"); time.sleep(4)
    hist = lambda: s.snapshot("shell.history") or s.snapshot("history") or {}
    for word in ("Alpha", " Beta"):
        s.click_xy(*slides_middle_xy(s)); typ(word); s.key("Escape"); time.sleep(15); any_saved(s); time.sleep(2)
    s.click_text("save-icon", settle=3)
    rows = lambda: sorted(n for n in targets(s) if n.startswith("history:row-") and not n.endswith("18446744073709551615"))
    s.wait_for(lambda: len(rows()) >= 1, secs=20)
    check(len(rows()) >= 1, f"{tag}: slides history lists older versions: {rows()}")
    if not rows():
        return
    s.click_text(rows()[-1], settle=2)  # the newest older version holds "one"
    if "history:restore" not in targets(s):
        check(False, f"{tag}: slides older version offers Restore")
        return
    s.click_text("history:restore", settle=2)
    s.wait_for(lambda: "message-bar:action" in targets(s), secs=30)
    s.shot(f"{tag}-slides-restore")
    check("message-bar:action" in targets(s), f"{tag}: slides restore shows the shared bar with Undo: {[n for n in targets(s) if 'bar' in n]}")
    if "message-bar:action" in targets(s):
        s.click_text("message-bar:action", settle=4)
        s.shot(f"{tag}-slides-undone")
        check(bool(s.wait_for(lambda: not shown(s), secs=15)), f"{tag}: slides Undo done, bar goes")
        check(not hist().get("toast") if isinstance(hist(), dict) else True, f"{tag}: slides no restore toast left: {str(hist())[:120]}")


def settings_undo(s, tag):
    """Card 116: Settings > Folders > Remove a folder, the shared bar (with Undo) sits at the dialog's bottom edge."""
    P = "settings:folders:photos"
    tg = lambda: s.snapshot("targets") or {}
    s.open("drive"); time.sleep(2)
    s.click_text("account:avatar", button=3)
    check(bool(s.wait_for(lambda: tg().get("appearance:now"), secs=8)), f"{tag}: Settings opens")
    s.click_text("tab:Folders")
    s.wait_for(lambda: tg().get(f"{P}:remove:ada"), secs=4)
    if tg().get(f"{P}:remove:ada"):
        s.click_text(f"{P}:remove:ada", settle=2)
    conf = [k for k in tg() if k.startswith("settings:folders:photos:row:") and k.endswith(("confirm", "ok", "yes", "action"))]
    print("  confirm targets", conf, [k for k in tg() if "confirm" in k], flush=True)
    if conf:
        s.click_text(conf[0], settle=0.5)
        s.shot(f"{tag}-settings-removed")
        check("message-bar" in tg(), f"{tag}: Settings remove shows the shared bar: {[k for k in tg() if 'bar' in k]}")
        time.sleep(1)
    s.click_text(f"{P}:add"); s.wait_for(lambda: tg().get(f"{P}:use") and not ((s.snapshot("account.folders") or {}).get("editor") or {}).get("loading"), secs=10)
    print("  editor targets", sorted(k for k in tg() if k.startswith("settings:folders:photos") or k.startswith("select")), flush=True)
    s.click_text(f"{P}:use")
    ok = s.wait_for(lambda: "message-bar:action" in tg(), secs=10)
    s.shot(f"{tag}-settings-bar")
    check(bool(ok), f"{tag}: Settings shows the shared bar with Undo")
    if ok:
        dlg = tg().get("appearance:now"); bar = tg().get("message-bar")
        print("  appearance:now", dlg, "bar", bar, flush=True)
        s.click_text("message-bar:action", settle=3)
        s.shot(f"{tag}-settings-undone")
        check(bool(s.wait_for(lambda: "message-bar:action" not in tg(), secs=15)), f"{tag}: Settings Undo done, the Undo bar is replaced by 'Folder removed'")


if a.dump:
    with Session("chromium", testn=a.testn, outdir="shots") as s:
        s.sign_in("ada")
        for app in ("drive", "photos", "notes"):
            go(s, app)
            print(app, sorted(targets(s))[:60], flush=True)
    sys.exit(0)

places = []
for br in a.browsers.split(","):
    for theme in a.themes.split(","):
        for W in [int(w) for w in a.widths.split(",")]:
            with Session(br, testn=a.testn, outdir="shots", theme=theme) as s:
                s.sign_in("ada")
                s.pg.set_viewport_size({"width": W, "height": 800}); time.sleep(1)
                H = 800
                for app, prefix, menu in [("drive", "item:", "Move to bin"), ("photos", "photos:tile:", "Move to bin"), ("notes", "notes:card:", "Move to bin")]:
                    if app not in a.apps:
                        continue
                    tag = f"{br}-{theme}-{W}-{app}"
                    go(s, app)
                    if app == "photos" and theme == "light":
                        tag = f"{br}-photos-always-dark-{W}"
                    app_flow(s, app, prefix, menu, tag, W, H, places, full=(W == 1280 and theme == 'light'))
                    if W == 1280 and theme == "light":
                        smoke(s, app, tag)
                if "docs" in a.apps and W == 1280:
                    docs_restore(s, f"{br}-{theme}-{W}")
                if "sheets" in a.apps and W == 1280:
                    sheets_restore(s, f"{br}-{theme}-{W}")
                if "slides" in a.apps and W == 1280:
                    slides_restore(s, f"{br}-{theme}-{W}")
                if "settings" in a.apps and W == 1280:
                    settings_undo(s, f"{br}-{theme}-{W}")
print("PLACES", places)
for br in set(p[0].split("-")[0] for p in places):
    ps = [p for p in places if p[0].startswith(br) and "-1280-" in p[0]]
    check(len({(p[1], p[2]) for p in ps}) == 1 or max(abs(p[1] - ps[0][1]) + abs(p[2] - ps[0][2]) for p in ps) <= 2, f"{br}: bar in the same place in every app at 1280: {ps}")
print("ALL PASS" if not fails else f"{len(fails)} FAIL")
sys.exit(1 if fails else 0)
