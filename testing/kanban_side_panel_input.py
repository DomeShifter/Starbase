#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check of the shared side panel (card #54 step 2): Kanban card details, Sheets and Docs
version history. Per app, in Chromium and Firefox (light):
 1. 1600 x 900: open the panel (360 px wide, read from the grip target: width = window - grip x);
 2. drag the grip 100 px left: ~460; far right stops at 280; far left at half the window;
 3. close X shuts it; open again: same width; reload, open again: same width;
 4. 1000 x 800: panel still opens (it lies over the content); screenshots: -wide, -resized, -narrow.
Card #88 (board controls), `--only board`: the board has no "Number cards" tick box; the board "..." menu
(kanban:board-menu) holds a "Number cards" row (kanban:numbering); clicking it numbers the cards (snapshot
kanban.numbering true, a "#1" title appears: Card one -> "#1 Card one" is drawn, so check the saved file); a reload keeps
it; the card panel's Label/Due boxes (kanban:card-label, kanban:card-due) take typing; the footer has
"Archive card" (kanban:archive-card) and "Apply card" (kanban:apply-card), Apply saves the edit.
Run:  kanban_side_panel_input.py --testn N [--only kanban|sheets|docs|board]"""
import argparse, os, subprocess, sys, time
from pathlib import Path
from uuid import uuid4
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

W = 1600
APPS = {
    "kanban": dict(panel="kanban:card-panel", grip="kanban:card-panel-grip", close="kanban:card-close"),
    "sheets": dict(panel="versions:panel", grip="versions:grip", close="versions:close"),
    "docs": dict(panel="versions:panel", grip="versions:grip", close="versions:close"),
}


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def goto_new_tab(s):
    """A board opens in a new browser tab: follow it (the hook lives in that page)."""
    pages = s.pg.context.pages
    if len(pages) > 1:
        s.pg = pages[-1]; s.pg.bring_to_front()
        s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(3)


def kanban_board(s):
    s.open("drive")
    name = f"Panel {uuid4().hex[:6]}"
    s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
    s.pg.keyboard.type(name); s.click_text("kanban:create")
    assert s.wait_text("kanban:save:saved")
    root = s.base + "/api/files"
    row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
    api = root + "/" + row["id"]
    data = s.pg.request.get(api).json()
    data["columns"][0]["cards"] = [{"title": "Card one", "number": None, "description": "Some text", "label": "", "due": "", "checklist": []}]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return name, row["id"]


def run_app(s, br, app, res):
    t = APPS[app]
    s.pg.set_viewport_size({"width": W, "height": 900})
    tg = lambda: s.snapshot("targets") or {}
    width = lambda: round(s.pg.evaluate("window.innerWidth") - tg()[t["grip"]][0]) if t["grip"] in tg() else None
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br} {app}: {n}", d, flush=True))

    def open_it():
        if app == "kanban":
            if "kanban:card:0:0" not in tg():
                s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
            s.click_text("kanban:expand:0:0")
        else:
            s.click_text("save-icon")
        return poll(lambda: t["panel"] in tg() and width() is not None, 20)

    def drag(dx):
        x, y = tg()[t["grip"]]
        s._at(x, y); subprocess.run(["xdotool", "mousedown", "1"], check=True)
        for k in range(1, 11): s._at(x + dx * k / 10, y)
        subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(1)
        return width()

    if app == "kanban":
        name, bid = kanban_board(s)
    else:
        t0 = time.time() - 5
        s.open(app); time.sleep(4)
        s.click_xy(640, 420 if app == "docs" else 300); subprocess.run(["xdotool", "type", "hello" if app == "docs" else "5"]); time.sleep(1); subprocess.run(["xdotool", "key", "Return"]) if app == "sheets" else None; time.sleep(3)
        if app == "sheets":
            s.click_xy(700, 300); subprocess.run(["xdotool", "type", "6"]); time.sleep(1); subprocess.run(["xdotool", "key", "Return"])
            # Wait until the server really holds a saved earlier version of the new sheet (not a fixed sleep).
            def saved():
                for f in s.pg.request.get(s.base + "/api/files").json()["files"]:
                    if f["modified"] >= t0 and f["name"].endswith(".xlsx") and s.pg.request.get(s.base + f"/api/files/{f['id']}/versions").json():
                        return True
            assert poll(saved, 90), "sheet never reached a saved version"
        poll(lambda: "save-icon" in tg(), 30); time.sleep(5)
    ok = open_it()
    w = width()
    rec("opens at 360", ok and w is not None and abs(w - 360) <= 8, f"width={w}")
    s.shot(f"{br}-{app}-1-wide")
    w = drag(-100); rec("drag left -> ~460", w is not None and 450 <= w <= 470, f"width={w}")
    s.shot(f"{br}-{app}-2-resized")
    w = drag(500); rec("far right stops at 280", w is not None and abs(w - 280) <= 8, f"width={w}")
    w = drag(-1000); rec("far left stops at half (800)", w is not None and abs(w - 800) <= 8, f"width={w}")
    w = drag(380); keep = w
    s.click_text(t["close"]); time.sleep(1)
    rec("close X shuts it", poll(lambda: t["panel"] not in tg(), 5))
    open_it(); w2 = width(); rec("reopen: same width", w2 is not None and abs(w2 - keep) <= 3, f"{keep} -> {w2}")
    def narrow():
        s.pg.set_viewport_size({"width": 1000, "height": 800}); time.sleep(2)
        rec("narrow window: panel still there", t["panel"] in tg()); s.shot(f"{br}-{app}-3-narrow")
    if app == "kanban":
        s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(6)
        if t["panel"] not in tg(): open_it()
        w3 = width(); rec("after reload: same width", w3 is not None and abs(w3 - keep) <= 3, f"{keep} -> {w3}")
        narrow()
    else:  # a new document has no versions to show after a reload: check the narrow overlay first, then the stored width
        (open_it() if t["panel"] not in tg() else None); narrow()
        s.open(app); time.sleep(4)
        key = {"sheets": "starbase.side.sheets-versions", "docs": "starbase.side.docs-versions"}[app]
        v = s.pg.evaluate(f"localStorage.getItem('{key}')")
        rec("after reload: width kept in storage", bool(v) and str(keep) in v, f"{v}")


def run_board(s, br, res):
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br} board: {n}", d, flush=True))
    tg = lambda: s.snapshot("targets") or {}
    name, bid = kanban_board(s)
    s.open("drive", path=f"/?test=&board={bid}"); assert s.wait_text("kanban:card:0:0")
    rec("no Number cards tick box on the board", "kanban:numbering" not in tg())
    s.click_text("kanban:board-menu"); time.sleep(1)
    rec("menu has the Number cards row", "kanban:numbering" in tg())
    s.shot(f"{br}-board-1-menu")
    s.click_text("kanban:numbering")
    rec("numbering on", poll(lambda: s.snapshot("home.kanban.numbering") is True, 10))
    rec("board saved", s.wait_text("kanban:save:saved"))
    s.shot(f"{br}-board-2-numbered")
    s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(6)
    rec("numbering kept after reload", poll(lambda: s.snapshot("home.kanban.numbering") is True, 20))
    s.click_text("kanban:expand:0:0")
    rec("card panel opens with footer buttons", poll(lambda: "kanban:apply-card" in tg() and "kanban:archive-card" in tg(), 10))
    s.click_text("kanban:card-label"); s.pg.keyboard.type("urgent")
    s.click_text("kanban:card-due"); s.pg.keyboard.type("2026-12-24")
    s.shot(f"{br}-board-3-card")
    s.click_text("kanban:apply-card")
    rec("Apply card saves label and due", poll(lambda: next((c for c in (s.pg.request.get(s.base + "/api/files/" + bid).json()["columns"][0]["cards"]) if c["label"] == "urgent" and c["due"] == "2026-12-24"), None) is not None, 20))
    cols = lambda: s.pg.request.get(s.base + "/api/files/" + bid).json()
    # column dialog: Apply column renames and saves
    s.click_text("kanban:column-edit:0"); time.sleep(1)
    rec("column dialog shows Apply column", "kanban:column-apply" in tg())
    s.click_text("kanban:column-name"); s.pg.keyboard.press("Control+A"); s.pg.keyboard.type("Doing")
    s.shot(f"{br}-board-4-column")
    s.click_text("kanban:column-apply")
    rec("Apply column renames", poll(lambda: cols()["columns"][0].get("name", cols()["columns"][0].get("title")) == "Doing", 20))
    # Reload: a change by someone else shows the banner, Reload picks it up
    d = cols(); row = next(r for r in s.pg.request.get(s.base + "/api/files").json()["files"] if r["id"] == bid)
    d["columns"][0]["cards"].append({"title": "Remote card", "number": None, "description": "", "label": "", "due": "", "checklist": []})
    assert s.pg.request.put(s.base + "/api/files/" + bid, data=d, headers={"If-Match": row["version"]}).ok
    # no local edits: the board refreshes by itself (poll) and shows the remote card
    rec("outside change shows without a click", poll(lambda: "kanban:card:0:1" in tg(), 30))
    # with an open card being edited the notice + Reload button appear; Reload picks the outside change up
    s.click_text("kanban:add:0"); s.click_text("kanban:card-title"); s.pg.keyboard.type("Typing")
    d = cols(); row = next(r for r in s.pg.request.get(s.base + "/api/files").json()["files"] if r["id"] == bid)
    d["columns"][0]["cards"].append({"title": "Second outside", "number": None, "description": "", "label": "", "due": "", "checklist": []})
    assert s.pg.request.put(s.base + "/api/files/" + bid, data=d, headers={"If-Match": row["version"]}).ok
    rec("Reload button appears (card being edited)", poll(lambda: "kanban:reload-dialog" in tg(), 30))
    s.shot(f"{br}-board-4b-notice")
    s.click_text("kanban:reload-dialog")
    rec("Reload shows the outside card", poll(lambda: "Second outside" in str(s.snapshot("home.kanban.columns")), 15))
    s.pg.keyboard.press("Escape"); time.sleep(1)
    # untick Number cards again
    s.click_text("kanban:board-menu"); time.sleep(1); s.click_text("kanban:numbering")
    rec("numbering off", poll(lambda: s.snapshot("home.kanban.numbering") is False, 10))
    s.pg.reload(wait_until="commit"); s.pg.wait_for_function("window.starsheets", timeout=180000); time.sleep(6)
    rec("numbering off kept after reload", poll(lambda: s.snapshot("home.kanban.numbering") is False, 20))
    # Archive card removes it
    n0 = len(cols()["columns"][0]["cards"])
    s.click_text("kanban:expand:0:1"); poll(lambda: "kanban:archive-card" in tg(), 10)
    s.click_text("kanban:archive-card")
    rec("Archive card removes the card", poll(lambda: len(cols()["columns"][0]["cards"]) == n0 - 1, 20), f"{n0} -> {len(cols()['columns'][0]['cards'])}")
    s.shot(f"{br}-board-5-final")


def check(br, testn, only):
    res = []
    if only == "board":
        try:
            with Session(br, testn=testn, theme="light") as s:
                s.sign_in(); run_board(s, br, res)
        except Exception as e:
            res.append(False); print(f"FAIL {br} board: exception {e!r}", flush=True)
        return all(res)
    for app in APPS:
        if only and app != only: continue
        try:
            with Session(br, testn=testn, theme="light") as s:
                s.sign_in(); run_app(s, br, app, res)
        except Exception as e:
            import traceback; res.append(False); print(f"FAIL {br} {app}: exception {e!r}", traceback.format_exc()[-400:], flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=23); ap.add_argument("--only")
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/ksp", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/kb88")))
    ok = all([check(b, a.testn, a.only) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
