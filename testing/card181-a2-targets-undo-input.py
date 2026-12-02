#!/usr/bin/env python3
"""Real-input check of card 181 PR A2 (spec rows 11, 12), Chromium + Firefox, 1280 and 960 wide (Photos is dark).
Run:  python3 testing/card181-a2-targets-undo-input.py <TESTN> [chromium|firefox]   (ships itself to CT105).
Data: ada's library seeded with 15+ pictures, at least one day holding 3+ of them, and pictures with a place.
Per browser and width:
 1. Upload (row 11): click `photos:upload` (side menu top): `photos:upload:files` and `photos:upload:folder`
    are in targets. (Clicking files opens the browser's file picker: the verify helper attaches files with
    Playwright's file chooser there.) Esc closes the menu.
 2. People (row 11): open People (side menu `photos:menu:view:people`). If faces are off, `people:enable`
    is in targets (owner).
 3. Places (row 11): open Places, switch to List (`places:switch-list`): at least one `places:card:<NAME>`
    target; clicking it opens the place (home.photos.count > 0).
 4. Undo by click (row 12): back to the library; tick day 0 (`photos:day:0`), note n = tiles in that day,
    count before = home.photos.count. Click `photos:sel:move-to-bin`; wait until home.undoWaiting == 0 and the
    count dropped by n. `message:undo` is in targets: click it; wait until home.undoing is false: count is
    back to before (assert home.photos.count, the tiles, not the header text).
 5. Undo by Ctrl+Z (row 12): repeat 4, but press Ctrl+Z straight after the
    Bin (the day tick keeps focus; that focus used to swallow Ctrl+Z): count back. home.photos.keysFree true.
 6. Ctrl+Z while typing (verify): bin a day, click the search box, type "x", Backspace, Ctrl+Z: the Photos
    undo must NOT run (home.undoing stays false; after clearing the box the count is still the binned one);
    then the Undo button restores the day.
 7. Esc / Ctrl+A (verify): tick tile 0 (focus on the tick box), Ctrl+A selects every tile
    (home.photos.library.selected == count), Esc clears it (0).
 8. Smoke: click (tick) + type (search) above, and wheel-scroll the grid (picture changes).
 9. 640 wide: library shot for the mockup side-by-side.
Exit 1 on any FAIL; missing data FAILS."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def targets(s):
    return snap(s, "targets")


def count(s):
    return int(snap(s, "home.photos").get("count") or 0)


def wait(s, cond, secs=10):
    end = time.time() + secs
    while time.time() < end:
        if cond():
            return True
        time.sleep(0.4)
    return False


def open_photos(s):
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2)


def bin_day_then(s, b, w, how):
    before = count(s)
    if not check("photos:day:0" in targets(s), f"{b} {w} {how}: day 0 tick shown"):
        return
    s.click_text("photos:day:0"); time.sleep(0.8)
    s.click_text("photos:sel:move-to-bin")
    gone = wait(s, lambda: snap(s, "home").get("undoWaiting") == 0 and count(s) < before)
    after = count(s)
    check(gone, f"{b} {w} {how}: day moved to the Bin ({before} -> {after})")
    s.shot(f"c181a2-{b}-{w}-{how}-binned")
    if how == "click":
        if not check("message:undo" in targets(s), f"{b} {w}: message:undo target shown"):
            return
        s.click_text("message:undo")
    else:
        check(snap(s, "home.photos").get("keysFree") is True, f"{b} {w}: keysFree after the Bin")
        s.pg.keyboard.press("Control+z")
    back = wait(s, lambda: not snap(s, "home").get("undoing") and count(s) == before, 15)
    check(back, f"{b} {w} {how}: Undo brings them back ({after} -> {count(s)}, want {before})")
    s.shot(f"c181a2-{b}-{w}-{how}-undone")
    if how == "click":
        s.shot(f"c181a2-{b}-{w}-library")


def tick(s, i):
    t = targets(s).get(f"photos:tile:{i}"); z = snap(s, "target_sizes").get(f"photos:tile:{i}")
    if not check(bool(t) and bool(z), f"tile {i} rect for the tick box"):
        return False
    s.click_xy(float(t[0]) - float(z[0]) / 2 + 16, float(t[1]) - float(z[1]) / 2 + 16); time.sleep(0.6)
    return True


def selected(s):
    v = snap(s, "home.photos").get("library", {}).get("selected")
    check(v is not None, "home.photos.library.selected present")
    return v


def typing_ctrlz(s, b, w):
    before = count(s)
    if not check("photos:day:0" in targets(s), f"{b} {w} typing: day 0 tick shown"):
        return
    s.click_text("photos:day:0"); time.sleep(0.8)
    s.click_text("photos:sel:move-to-bin")
    wait(s, lambda: snap(s, "home").get("undoWaiting") == 0 and count(s) < before)
    after = count(s)
    if not check(after < before, f"{b} {w} typing: day binned ({before} -> {after})"):
        return
    s.click_text("photo-search"); time.sleep(0.5)
    check(snap(s, "home.photos").get("keysFree") is False, f"{b} {w} typing: keysFree false in the search box")
    s.pg.keyboard.type("x", delay=40); time.sleep(0.6); s.pg.keyboard.press("Backspace"); time.sleep(1)
    s.pg.keyboard.press("Control+z"); time.sleep(2.5)
    check(not snap(s, "home").get("undoing"), f"{b} {w} typing: Ctrl+Z in the search box did not start the Photos undo")
    q = snap(s, "home.photos").get("query") or ""
    print(f"INFO {b} {w}: query after Ctrl+Z in the box {q!r}", flush=True)
    if q and "photo-search:clear" in targets(s):
        s.click_text("photo-search:clear"); time.sleep(1.5)
    check(wait(s, lambda: count(s) == after, 6), f"{b} {w} typing: still binned after Ctrl+Z in the box ({count(s)}, want {after})")
    if check("message:undo" in targets(s), f"{b} {w} typing: Undo still offered"):
        s.click_text("message:undo")
        check(wait(s, lambda: not snap(s, "home").get("undoing") and count(s) == before, 15), f"{b} {w} typing: Undo button restores ({count(s)}, want {before})")


def esc_ctrla(s, b, w):
    n = count(s)
    if not tick(s, 0):
        return
    check(selected(s) == 1, f"{b} {w}: tick selects 1 ({selected(s)})")
    s.pg.keyboard.press("Control+a"); time.sleep(1)
    check(selected(s) == n and n > 0, f"{b} {w}: Ctrl+A after the tick selects all ({selected(s)}, want {n})")
    s.key("Escape"); time.sleep(0.8)
    check(selected(s) == 0, f"{b} {w}: Esc clears the selection ({selected(s)})")


def smoke_wheel(s, b, w):
    tile = targets(s).get("photos:tile:0")
    if check(tile is not None, f"{b} {w} smoke: a tile to scroll"):
        before = s.pg.screenshot()
        s.pg.mouse.move(float(tile[0]), float(tile[1])); s.pg.mouse.wheel(0, 900); time.sleep(1)
        check(s.pg.screenshot() != before, f"{b} {w} smoke: wheel scrolls the grid")
        s.pg.mouse.wheel(0, -3000); time.sleep(0.8)


def run(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
    open_photos(s)
    s.click_text("photos:upload"); time.sleep(0.8)
    t = targets(s)
    check("photos:upload:files" in t and "photos:upload:folder" in t, f"{b} {w}: upload menu rows named")
    s.key("Escape"); time.sleep(0.5)
    s.click_text("photos:menu:view:people"); time.sleep(2.5)
    view = snap(s, "home.photos").get("people", {})
    print(f"INFO {b} {w}: people page {view}", flush=True)
    if "empty:people-off" in targets(s):
        check("people:enable" in targets(s), f"{b} {w}: people:enable shown on the off page")
    s.click_text("photos:menu:view:places"); time.sleep(2.5)
    if "places:switch-list" in targets(s):
        s.click_text("places:switch-list"); time.sleep(1.5)
    cards = sorted(k for k in targets(s) if k.startswith("places:card:"))
    if check(bool(cards), f"{b} {w}: place cards named ({cards[:3]})"):
        s.click_text(cards[0])
        check(wait(s, lambda: count(s) > 0), f"{b} {w}: opening {cards[0]} shows its pictures")
    open_photos(s)
    bin_day_then(s, b, w, "click")
    bin_day_then(s, b, w, "ctrlz")
    typing_ctrlz(s, b, w)
    esc_ctrla(s, b, w)
    smoke_wheel(s, b, w)


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            for w in (1280, 960):
                run(s, b, w)
            s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
            open_photos(s); s.shot(f"c181a2-{b}-640-library")
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c181a2", shots_to=os.path.expanduser("~/.cache/starbase-shots/a181b")))
