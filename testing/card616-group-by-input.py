#!/usr/bin/env python3
"""Card 616: Group by in Drive, in a real browser: choose it in the Sort menu, it is there after a reload; Shift+click
from one group into the next selects what stands between (list and grid); the viewer's next picture is the next one on
the page; a new empty folder stands under Today while it is named, named and after a reload; the headings agree with
the browser's own calendar. Also: no Sort button on Recent and in the Bin.
Real clicks and keys, an own account with made-up files. SBK_BROWSER=chromium|firefox. Exit 1 on any FAIL, 3 when blind."""
import io, os, subprocess, sys, time
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what}", str(d)[:500], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((90, 60), 60).resize((600, 400)).convert("RGB").rotate(i * 40).save(b, "JPEG", quality=80)
    return b.getvalue()


def key(*keys, pause=0.7):
    for k in keys:
        subprocess.run(["xdotool", "key", k], check=True)
        time.sleep(pause)


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    api = p.context.request

    def put(folder, name, data):
        r = api.post(f"{base}/api/files?folder={folder}&name={name}&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
        assert r.status in (200, 201), (r.status, r.text()[:200])
        return r.json()["id"]

    def binned():
        r = api.get(f"{base}/api/bin")
        assert r.status == 200, r.status
        return {x["name"] for x in r.json()}

    def wait(fn, secs=20):
        end = time.time() + secs
        while time.time() < end:
            v = fn()
            if v:
                return v
            time.sleep(0.4)
        return None

    def sort(): return U.home(p).get("sort") or {}
    def heads(): return [g["words"] for g in sort().get("groups") or []]
    def picked(): return U.home(p).get("selected") or 0

    def drive():
        s.goto("/?app=drive&test")
        U.wait_target(p, "item:Trips")
        time.sleep(0.8)

    def shift_click(name):
        x, y = U.targets(p)["item:" + name]
        p.mouse.move(x, y)
        time.sleep(0.3)
        p.keyboard.down("Shift")
        p.mouse.click(x, y)
        p.keyboard.up("Shift")
        time.sleep(0.8)

    def choose(row, group):
        """A row of the Sort menu's Group by; False where the page has none (today's version)."""
        U.click_target(p, "Sort", settle=1.0)
        if row not in U.targets(p):
            print("no row", row, sorted(k for k in U.targets(p) if "roup" in k or "old" in k), flush=True)
            s.shot(f"c616-{B}-no-row")
            key("Escape")
            return False
        U.click_target(p, row, settle=1.0)
        return bool(wait(lambda: sort().get("group") == group, 6))

    with U.setup_phase("made-up files"):
        ids = {}
        for n in ["Trips", "Recipes"]:
            r = api.post(f"{base}/api/folders?name={n}&parent={me}")
            assert r.status in (200, 201), (r.status, r.text()[:200])
        for i, n in enumerate(["beach.jpg", "alps.jpg", "city.jpg"]):
            ids[n] = put(me, n, picture(i))
        for n in ["budget.csv", "wages.csv"]:
            ids[n] = put(me, n, b"a,b\n1,2\n")
        for n in ["notes.txt", "ideas.txt"]:
            ids[n] = put(me, n, b"some words")
        drive()
        assert "Sort" in U.targets(p), sorted(U.targets(p))[:80]

    ORDER = ["budget.csv", "wages.csv", "alps.jpg", "beach.jpg", "city.jpg", "ideas.txt", "notes.txt"]
    check(choose("Group by type", "type"), "the Sort menu has Group by, Type")
    check(heads() == ["Folders", "Spreadsheets", "Images", "Text files"], "headings by type", heads())
    s.shot(f"c616-{B}-type")
    time.sleep(2.5)
    drive()
    check(heads() == ["Folders", "Spreadsheets", "Images", "Text files"], "still grouped after a reload", heads())

    for view in ["one", "other"]:
        U.click_target(p, "item:wages.csv", settle=0.9)
        shift_click("beach.jpg")
        want = ["wages.csv", "alps.jpg", "beach.jpg"]
        check(picked() == 3, f"Shift+click across a heading takes three, {view} view", picked())
        key("Delete")
        gone = wait(lambda: binned() if len(binned()) >= 3 else None, 10) or binned()
        check(gone == set(want), f"and they are the three between, {view} view", sorted(gone))
        key("ctrl+z")
        assert wait(lambda: not binned(), 15), ("Undo brought them back?", sorted(binned()))
        wait(lambda: len([n for n in sort().get("order") or [] if n in ids]) == len(ORDER), 10)
        check([n for n in sort().get("order") or [] if n in ids] == ORDER, f"the order, {view} view", sort().get("order"))
        key("Escape")
        if view == "one":
            was = U.home(p).get("list")
            U.click_target(p, "Grid" if was else "List", settle=1.2)
            check(U.home(p).get("list") != was, "the other view is shown")

    # The viewer goes on to the next picture of the page.
    p.mouse.dblclick(*U.targets(p)["item:alps.jpg"][:2])
    viewer = lambda: ((U.home(p).get("photos") or {}).get("viewer") or {}).get("id")
    check(wait(lambda: viewer() == ids["alps.jpg"], 12), "the viewer is open", viewer())
    key("Right", pause=1.5)
    check(viewer() == ids["beach.jpg"], "the next picture is the next on the page", viewer())
    key("Escape", pause=1.0)
    if viewer():
        key("Escape", pause=1.0)  # the first one closed the viewer's Info
    assert wait(lambda: viewer() is None, 10), ("the viewer did not close", viewer())
    time.sleep(1.0)

    # Dates: the browser's calendar, not the test's.
    check(choose("Group by date", "date"), "Group by, Date modified")
    if "Folders at top" not in U.targets(p):
        U.click_target(p, "Sort", settle=1.0)
    U.click_target(p, "Folders at top", settle=1.0)
    key("Escape")
    check(heads() == ["Today"], "everything made now is under Today, folders too", heads())
    U.click_target(p, "New", settle=1.0)
    U.click_target(p, "New folder", settle=1.5)
    first = lambda: (sort().get("order") or [""])[0]
    check(heads() == ["Today"] and wait(lambda: first() == "New folder", 8), "a new folder: first under Today", (heads(), first()))
    subprocess.run(["xdotool", "type", "--delay", "60", "Zebra"], check=True)
    key("Return", pause=2.0)
    check(heads() == ["Today"] and "Zebra" in (sort().get("order") or []), "named: still under Today", (heads(), sort().get("order")))
    time.sleep(1.5)
    drive()
    check(heads() == ["Today"] and "Zebra" in (sort().get("order") or []), "after a reload: still under Today", (heads(), sort().get("order")))

    # Pages with an order of their own.
    for page, row in [("Recent", "nav:Recent"), ("Bin", "nav:Bin")]:
        U.click_target(p, row if row in U.targets(p) else page, settle=1.5)
        check("Sort" not in U.targets(p), f"{page}: no Sort button")
        s.shot(f"c616-{B}-{page.lower()}")

print(f"{len(FAILS)} FAIL", FAILS, flush=True)
sys.exit(1 if FAILS else 0)
