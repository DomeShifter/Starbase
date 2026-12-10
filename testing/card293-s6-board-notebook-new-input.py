"""Card 293 S6 real input: Drive's New > "New Kanban board" and Notes' "+" Notebook open the shared New
popup; Cancel makes nothing, Create makes exactly one; plus the smoke part (click into the page, type,
wheel-scroll, each asserted). Run via the kit:
  ~/.claude/tools/starbase-browser-kit run b293s6 testing/card293-s6-board-notebook-new-input.py
Exit 1 on any FAIL; a target that cannot be found exits 3 (INVALID, the test is broken)."""
from urllib.parse import quote
import json, os, sys, time
from starbase_browser import session

FAILS = []
BR = sys.argv[sys.argv.index("--browser") + 1] if "--browser" in sys.argv else (os.environ.get("SBK_BROWSER") or "chromium")


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    got = json.loads(p.evaluate("async () => await window.starsheets.wait(window.starsheets.state())"))
    return got.get("ok") or {}


def targets(p):
    return state(p).get("targets") or {}


def wait(fn, secs=30):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(0.4)
    return None


def click_t(p, name, secs=15):
    xy = wait(lambda: targets(p).get(name), secs)
    if not xy:
        print(f"INVALID: no target {name!r}; have", sorted(targets(p))[:40], flush=True)
        raise SystemExit(3)
    p.mouse.click(xy[0], xy[1])
    time.sleep(0.8)
    return xy


def boards_in(s, folder):
    # In spaces mode GET api/files?folder= answers only mounted/shared roots (main.rs ~3241); an owner's own folder is read from the full list.
    r = s.ctx.request.get(s.base + "/api/files")
    if not r.ok:
        print(f"INVALID: GET api/files -> {r.status} {r.text()[:200]}", flush=True)
        raise SystemExit(3)
    return sorted(f["name"] for f in r.json().get("files", []) if f.get("folder") == folder and f["name"].endswith(".kanban"))


def notebooks(s):
    r = s.ctx.request.get(s.base + "/api/notes")
    if not r.ok:
        print(f"INVALID: GET api/notes -> {r.status} {r.text()[:200]}", flush=True)
        raise SystemExit(3)
    return sorted(row.get("name", "") for row in r.json().get("rows", []))


def drive_board(s, folder, stem):
    p = s.page
    s.goto(f"/?test&dir={quote(folder)}")
    time.sleep(3)
    before = boards_in(s, folder)
    # Cancel makes nothing.
    click_t(p, "drive:menu:new")
    click_t(p, "New Kanban board")
    check("new:create" in wait(lambda: targets(p) if "new:create" in targets(p) else None, 10) or {}, "Drive New > Kanban board shows the popup")
    s.shot("b293s6-board-popup")
    click_t(p, "new:cancel") if "new:cancel" in targets(p) else p.keyboard.press("Escape")
    time.sleep(1)
    check("new:create" not in targets(p), "Cancel closes the popup")
    check(boards_in(s, folder) == before, "Cancel makes no board")
    # Create makes exactly one, named as typed (smoke: type into the name box).
    click_t(p, "drive:menu:new")
    click_t(p, "New Kanban board")
    p.keyboard.press("Control+a")
    p.keyboard.type(stem)
    time.sleep(0.5)
    click_t(p, "new:create")
    p.mouse.click(*targets(p).get("new:create", (1, 1)))  # a second press must make no second board
    made = wait(lambda: [b for b in boards_in(s, folder) if b not in before], 20) or []
    time.sleep(2)
    made = [b for b in boards_in(s, folder) if b not in before]
    check(made == [f"{stem}.kanban"], f"Create makes exactly one board: {made}")
    check(wait(lambda: "board=" in p.url, 15) is not None, f"the board opens in this tab ({p.url.split('?')[-1][:60]})")
    # Smoke on the opened board: click into the page and wheel-scroll, each asserted by the page answering.
    p.mouse.click(640, 400)
    p.mouse.wheel(0, 400)
    time.sleep(0.5)
    check(bool(targets(p)), "the page still answers after a click and a wheel-scroll")
    p.go_back()
    check(wait(lambda: "board=" not in p.url, 15) is not None, "Back returns to Drive")


def notes_book(s, stem):
    p = s.page
    s.goto("/?test&app=notes")
    time.sleep(3)
    before = notebooks(s)
    click_t(p, "notes:new-notebook")
    check("new:create" in targets(p), "Notes + Notebook shows the popup")
    check("new:change" not in targets(p), "no Save in for a notebook")
    s.shot("b293s6-notebook-popup")
    p.keyboard.press("Escape")
    time.sleep(1)
    check(notebooks(s) == before and "new:create" not in targets(p), "Esc makes no notebook")
    click_t(p, "notes:new-notebook")
    p.keyboard.press("Control+a")
    p.keyboard.type(stem)
    p.keyboard.press("Enter")
    time.sleep(3)
    added = [n for n in notebooks(s) if n not in before]
    check(added == [stem], f"Enter makes exactly one notebook: {added}")


def main():
    with session(browser=BR) as s:
        stamp = time.strftime("%H%M%S")
        r = s.ctx.request.post(s.base + f"/api/folders?name=b293s6-{BR}-{stamp}")
        if not r.ok:
            print("INVALID: cannot seed folder", r.status)
            raise SystemExit(3)
        folder = r.json()["path"]  # owner-prefixed path, as the full file list reports it
        print(f"SBK browser: {BR}", flush=True)
        drive_board(s, folder, f"Board {BR} {stamp}")
        notes_book(s, f"Book {BR} {stamp}")
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
