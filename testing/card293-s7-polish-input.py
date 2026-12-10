"""Card 293 S7 real input: the New popup polish. Drive > New > Kanban board inside a nested folder shows the
title "New Kanban board" and the folder path in "Save in"; Docs template descriptions (Drive > New >
Document, via the editor popup is covered by the S8 script); plus the smoke part (click, type, wheel-scroll).
Run via the kit:  ~/.claude/tools/starbase-browser-kit run b293s7 testing/card293-s7-polish-input.py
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


def targets(p):
    got = json.loads(p.evaluate("async () => await window.starsheets.wait(window.starsheets.state())"))
    return ((got.get("ok") or {}).get("targets")) or {}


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


def with_prefix(p, prefix):
    return [k for k in targets(p) if k.startswith(prefix)]


def main():
    with session(browser=BR) as s:
        stamp = time.strftime("%H%M%S")
        p = s.page
        r = s.ctx.request.post(s.base + f"/api/folders?name=b293s7-{BR}-{stamp}")
        if not r.ok:
            print("INVALID: cannot seed folder", r.status)
            raise SystemExit(3)
        folder = r.json()["path"]
        print(f"SBK browser: {BR}", flush=True)
        s.goto(f"/?test&dir={quote(folder)}")
        time.sleep(3)
        click_t(p, "drive:menu:new")
        click_t(p, "New Kanban board")
        wait(lambda: "new:create" in targets(p), 10)
        check(bool(with_prefix(p, "new:title:New Kanban board")), "the popup is titled New Kanban board")
        place = with_prefix(p, "new:place-text:")
        check(bool(place) and f"b293s7-{BR}-{stamp}" in place[0], f"Save in shows the folder path: {place}")
        s.shot("b293s7-board-popup")
        # Smoke: type into the name, click Cancel, wheel-scroll the page.
        p.keyboard.press("Control+a")
        p.keyboard.type(f"Smoke {stamp}")
        click_t(p, "new:cancel")
        check("new:create" not in targets(p), "Cancel closes the popup")
        p.mouse.click(640, 400)
        p.mouse.wheel(0, 400)
        time.sleep(0.5)
        check(bool(targets(p)), "the page still answers after a click and a wheel-scroll")
        # Narrow window: the path is shortened, Change... stays visible.
        p.set_viewport_size({"width": 640, "height": 800})
        time.sleep(1)
        if "drive:menu:new" not in targets(p):
            click_t(p, "Menu")  # narrow window: the side menu is behind the Menu button
            time.sleep(0.5)
        click_t(p, "drive:menu:new")
        click_t(p, "New Kanban board")
        wait(lambda: "new:create" in targets(p), 10)
        t = targets(p)
        check("new:change" in t and "new:place" in t and t["new:place"][0] < t["new:change"][0], "narrow: path left of Change...")
        s.shot("b293s7-board-popup-640")
    print("RESULT", "FAIL" if FAILS else "PASS", len(FAILS), flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    main()
