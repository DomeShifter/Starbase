#!/usr/bin/env python3
"""Real-input check of the shared Version history panel in Slides (card 151), desktop Chromium + Firefox,
light + dark, 1280 and 640 wide. Runs on the build box via ship_and_run:
    python3 testing/history-panel-input.py --testn 32
Steps (ada, editor): SMOKE (click into a slide, type, add slides, wheel-scroll the slide list), save three
versions, open the panel from the save-state clock, older row = read-only strip, X returns to the latest,
Restore -> toast with Undo -> Undo; panel width and a visible document at 1280 and 640.
Then bob (viewer, shared as view): the list shows, no Restore. Screenshots go to ~/.cache/starbase-shots/histsliv.
"""
import argparse, os, sys, time
from pathlib import Path

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", str(Path.home() / ".claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

fails = []


def check(name, ok, info=""):
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  {info}"), flush=True)
    if not ok:
        fails.append(name)


def hist(s):
    return s.snapshot("shell.history") or {}


def tgt(s, name):
    return (s.snapshot("targets") or {}).get(name)


def poll(cond, secs=20):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(0.5)
    return False


def older_row(s):
    return sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t != "history:row-0")  # row 0 = the file as it is now (rows are keyed by place, shared client)


def editor(br, theme, testn, shared):
    tag = f"{br}-{theme}"
    with Session(br, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("ada")
        s.open("slides")
        s.wait_for(lambda: s.snapshot("spelling") is not None, 40)
        s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
        # SMOKE: click into a slide, type, add slides, wheel the slide list
        s.click_xy(758, 320); time.sleep(1)
        s.pg.keyboard.type("Version one", delay=40)
        # autosave may clear the flag quickly: look for it right away, then for the "saving" bar state
        seen = poll(lambda: (s.snapshot("documents") or [{}])[0].get("dirty") or (s.snapshot("shell.bar.save") not in (None, "saved")), 6)
        check(f"{tag} smoke: typing into a slide marks the deck changed", seen, s.snapshot("documents"))
        s.key("Escape")
        for _ in range(9):
            s.hook("slide.new")
        time.sleep(1)
        check(f"{tag} smoke: slides added", (s.snapshot("slides") or 0) >= 8, s.snapshot("slides"))
        clip = {"x": 0, "y": 96, "width": 235, "height": 700}
        before = s.pg.screenshot(clip=clip)
        s._at(120, 400)
        moved = False
        for _ in range(3):
            s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            moved = s.pg.screenshot(clip=clip) != before
            if moved:
                break
        check(f"{tag} smoke: wheel scrolls the slide list", moved)
        # three saved versions
        for i in range(3):
            s.click_xy(758, 320); time.sleep(0.5)
            s.pg.keyboard.type(f" edit {i}", delay=30); time.sleep(0.5)
            s.pg.keyboard.press("Control+s")
            poll(lambda: (s.snapshot("documents") or [{}])[0].get("dirty"), 4)  # the typed edit must register first, else "not dirty" is true before anything was saved
            poll(lambda: not (s.snapshot("documents") or [{}])[0].get("dirty"))
            time.sleep(3)
        # open the panel
        s.click_text("save-icon")
        check(f"{tag} panel opens", poll(lambda: hist(s).get("open") is True), hist(s))
        poll(lambda: len(older_row(s)) >= 2)
        rows = older_row(s)
        check(f"{tag} list has older versions", len(rows) >= 2, (rows, hist(s), s.snapshot("documents")))
        r = tgt(s, rows[0]) if rows else None
        if r:
            # targets are click points: the row's centre sits inside a panel at most ~320 wide on the right edge
            check(f"{tag} panel is narrow (rows right of x=950 at 1280)", r[0] > 950, r)
        s.shot(f"{tag}-1280-open")
        # older row = read-only strip
        s.click_text(rows[0])
        check(f"{tag} older row: read-only strip", poll(lambda: hist(s).get("previewing") is True and hist(s).get("selected") is not None), hist(s))
        check(f"{tag} older row: Restore offered", tgt(s, "history:restore") is not None)
        c, st = tgt(s, "history:content"), tgt(s, "history:strip-room")
        check(f"{tag} slide area left of the panel and under the strip", c is not None and st is not None and c[0] < 950 and c[1] > st[1], (c, st))
        s.shot(f"{tag}-1280-older")
        # X returns to the latest, panel shows the live document again
        s.click_text("history:close")
        check(f"{tag} X returns to latest", poll(lambda: hist(s).get("previewing") is False and hist(s).get("open") is False), hist(s))
        # Restore + Undo
        s.click_text("save-icon"); poll(lambda: hist(s).get("open") is True); poll(lambda: len(older_row(s)) >= 2)
        s.click_text(older_row(s)[0]); poll(lambda: hist(s).get("selected") is not None)
        s.click_text("history:restore")
        check(f"{tag} restore shows Undo", poll(lambda: hist(s).get("toast") is not None, 30), hist(s))
        s.shot(f"{tag}-1280-restored")
        s.click_text("history:undo")
        check(f"{tag} undo", poll(lambda: hist(s).get("toast") is None, 30), hist(s))
        # 640 wide: panel still narrow, document still visible
        s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(2)
        if not hist(s).get("open"):
            s.click_text("save-icon"); poll(lambda: hist(s).get("open") is True)
        poll(lambda: len(older_row(s)) >= 1, 10)
        rows = older_row(s)
        r = tgt(s, rows[0]) if rows else None
        check(f"{tag} 640: panel open and list shown", bool(hist(s).get("open")) and r is not None, hist(s))
        if r:
            check(f"{tag} 640: panel row inside the window", 0 < r[0] < 640, r)
        s.shot(f"{tag}-640-open")
        if rows:
            s.click_text(rows[0]); time.sleep(1.5); s.shot(f"{tag}-640-older")
            c = tgt(s, "history:content")
            check(f"{tag} 640: slide area beside the panel", c is not None and c[0] < 640 - 260 / 2, c)
        # share with bob (viewer) once
        if not shared:
            rr = s.ctx.request.fetch(s.base + "/api/files")
            fid = [f["id"] for f in rr.json()["files"] if f["name"] == (s.snapshot("documents") or [{}])[0].get("path")][0]
            r2 = s.ctx.request.fetch(s.base + f"/api/files/{fid}/sharing", method="POST", data='{"people":{"bob":"view"}}',
                                     headers={"content-type": "application/json"})
            check("share with bob as viewer", r2.status < 400, r2.status)
            return fid
    return shared


def viewer(br, theme, testn, fid):
    tag = f"{br}-{theme}"
    with Session(br, testn=testn, outdir="shots", theme=theme) as s:
        s.sign_in("bob")
        s.open("slides", path=f"/slides/?file={fid}&test")
        s.wait_for(lambda: s.snapshot("spelling") is not None, 40); time.sleep(3)
        s.click_text("save-icon") if tgt(s, "save-icon") else s.click_text("bar:history")
        check(f"{tag} viewer: panel opens", poll(lambda: hist(s).get("open") is True), hist(s))
        poll(lambda: len(older_row(s)) >= 1)
        check(f"{tag} viewer: list shows", len(older_row(s)) >= 1, hist(s))
        rows = older_row(s)
        if rows:
            s.click_text(rows[0]); time.sleep(1.5)
        check(f"{tag} viewer: no Restore button", tgt(s, "history:restore") is None and hist(s).get("can_restore") is False, hist(s))
        s.shot(f"{tag}-viewer")


p = argparse.ArgumentParser()
p.add_argument("--testn", type=int, required=True)
p.add_argument("--remote", action="store_true")
a = p.parse_args()
if not a.remote:
    sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/hs151", shots_to=str(Path.home() / ".cache/starbase-shots/histsliv")))
for br in ("chromium", "firefox"):
    for theme in ("light", "dark"):
        fid = editor(br, theme, a.testn, None if theme == "light" else "x")
        if fid and fid != "x":
            viewer(br, theme, a.testn, fid)
print("FAILED: " + ", ".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
