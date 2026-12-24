#!/usr/bin/env python3
"""Card 612: on Photos' own pages (People, Albums, Places, Moments, Duplicates, Shared with me) the keys of Drive do nothing
to the Drive list behind them, and in a window over a list (Share) neither do Drive's keys nor the photo grid's.
Real keys (xdotool), an own account with made-up files; what is in the Bin is asked of the SERVER.
Controls in the same run: Ctrl+A, Delete in Drive does bin, Ctrl+A, Delete in All photos does bin, and Ctrl+Z on Albums
still brings files back (so the keys do arrive there). SBK_BROWSER=chromium|firefox. Exit 1 on any FAIL, 3 when blind."""
import io, json, os, subprocess, sys, time
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{B}] {what}", str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((90, 60), 60).resize((900, 600)).convert("RGB").rotate(i * 3).save(b, "JPEG", quality=80)
    return b.getvalue()


def key(*keys, pause=0.7):
    for k in keys:
        subprocess.run(["xdotool", "key", k], check=True)
        time.sleep(pause)


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    api = p.context.request

    def put(folder, name, data, kind="text/plain"):
        r = api.post(f"{base}/api/files?folder={folder}&name={name}&as_is=1", data=data, headers={"content-type": kind})
        assert r.status in (200, 201), (r.status, r.text()[:200])
        return r.json()["id"]

    def binned():
        r = api.get(f"{base}/api/bin")
        assert r.status == 200, r.status
        return {x["name"] for x in r.json()}

    def wait(fn, secs=25):
        end = time.time() + secs
        while time.time() < end:
            v = fn()
            if v:
                return v
            time.sleep(0.4)
        return None

    def h(): return U.home(p)
    def tab(): return ((h().get("photos") or {}).get("albums") or {}).get("tab")

    n_seed = 0

    def seed():
        """Two new files at the top of My files: their names."""
        global n_seed
        n_seed += 1
        names = [f"c612-{n_seed}-{x}.txt" for x in "ab"]
        for n in names:
            put(me, n, b"text of " + n.encode())
        return names

    def drive(names):
        """Drive, freshly loaded, its list on the screen."""
        s.goto("/?app=drive&test")
        for n in names:
            U.wait_target(p, "item:" + n)
        time.sleep(0.8)

    def photos(view):
        """From Drive to Photos and one of its pages, by clicks."""
        U.click_target(p, "workspace:switch")
        U.click_target(p, "apps:photos", settle=1.5)
        U.click_target(p, view, settle=1.5)
        p.mouse.move(700, 860)
        time.sleep(0.5)

    with U.setup_phase("seed and controls"):
        pics = [f"c612-pic{i}.jpg" for i in range(3)]
        fol = api.post(f"{base}/api/folders?name=Pics612").json()["path"]
        for i, n in enumerate(pics):
            put(fol, n, picture(i), "image/jpeg")
        r = api.post(f"{base}/api/photos/enable?folder={me}")
        print("enable", r.status, r.text()[:120])
        ready = lambda: sum(x.get("state") == "ready" for x in api.get(f"{base}/api/photos?all=1").json().get("photos") or []) >= 3
        assert wait(ready, 120), "the pictures never got ready"
        # Control: the same keys, the same reading, in Drive itself.
        f = seed()
        drive(f)
        U.select_items(p, f[:1])
        key("ctrl+a", "Delete")
        assert wait(lambda: set(f) <= binned(), 10), ("the control saw no file in the Bin", h().get("selected"))
        print("control: in Drive itself Ctrl+A, Delete bins", sorted(binned()), flush=True)
        # Ctrl+Z on one of Photos' pages goes on: the keys reach this page.
        photos("photos:menu:view:albums")
        key("ctrl+z")
        assert wait(lambda: not set(f) & binned(), 10), ("Ctrl+Z on Albums brought nothing back", sorted(binned()))
        print("control: Ctrl+Z on Albums brings them back", flush=True)
        views = sorted(k for k in U.targets(p) if k.startswith("photos:menu:view:"))
        shared = sorted(k for k in U.targets(p) if k.startswith("photos:tree:row:") and "shared" in k)
        print("views", views, "shared", shared, flush=True)
        views = [v for v in views if v.split(":")[-1] not in ("all", "bin", "favourites", "locked")] + shared[:1]
        assert len(views) >= 5, views

    for v in views:
        f = seed()
        drive(f)
        photos(v)
        at, was = tab(), h().get("crumbs")
        s.shot(f"c612-{B}-{at}")
        key("ctrl+a", "Delete")
        time.sleep(2.0)
        gone = sorted(binned())
        check(at not in (None, "photos") and not gone, f"{at}: Ctrl+A, Delete puts nothing in the Bin", gone)
        check(tab() == at and h().get("crumbs") == was, f"{at}: the page stays", (tab(), h().get("crumbs")))
        if gone:
            for x in api.get(f"{base}/api/bin").json():
                api.delete(f"{base}/api/bin")
                break
            if not [x for x in api.get(f"{base}/api/photos?all=1").json().get("photos") or []]:
                fol = api.post(f"{base}/api/folders?name=Pics612").json()["path"]
                for i, n in enumerate(pics):
                    put(fol, n, picture(i), "image/jpeg")

    # Something picked in Drive before going to Photos.
    f = seed()
    drive(f)
    U.select_items(p, f[:1])
    photos("photos:menu:view:albums")
    key("Delete")
    time.sleep(2.0)
    check(not set(f) & binned(), "a file picked in Drive, then Delete on Albums: not in the Bin", sorted(binned()))
    f = seed()
    drive(f)
    U.select_items(p, f[:1])
    photos("photos:menu:view:albums")
    was, tabs = h().get("crumbs"), len(p.context.pages)
    key("F2", "ctrl+x", "BackSpace", "Return")
    time.sleep(1.5)
    now = h()
    check(now.get("crumbs") == was and not now.get("clipboard") and tab() == "albums" and len(p.context.pages) == tabs,
          "F2, Ctrl+X, Backspace, Enter on Albums: nothing cut, opened or left", (now.get("crumbs"), now.get("clipboard"), len(p.context.pages), p.url))

    def beside(name):
        """The Share window is open; a click on its own top edge takes the caret out of its box."""
        d = U.wait_target(p, "share:dialog")
        time.sleep(1.5)
        s.shot(f"c612-{B}-{name}")
        p.mouse.click(d[0], d[1] - 186)
        time.sleep(0.6)

    # A window over Drive's list: Delete is not for the file behind it.
    f = seed()
    drive(f)
    U.context_menu(p, f[0], "Share…")
    beside("share")
    key("Delete")
    time.sleep(2.0)
    check("share:dialog" in U.targets(p), "the Share window is still open")
    check(not set(f) & binned(), "Drive, Share window open: Delete does not bin the file behind it", sorted(binned()))

    # The same over the photo grid, and then the control: without a window the grid's Delete works.
    f = seed()
    drive(f)
    photos("photos:menu:view:all")
    U.click_target(p, "photos:tile:0", ctrl=True)
    one = ((h().get("photos") or {}).get("head") or {}).get("selection")
    print("grid", one, sorted(k for k in U.targets(p) if k.startswith("photos:head:")), flush=True)
    U.click_target(p, "photos:head:sel:share", settle=1.5)
    beside("grid-share")
    key("Delete")
    time.sleep(2.0)
    check(not set(pics) & binned(), "All photos, Share window open: Delete bins no picture (Share has let go of the tick: the kittest covers a tick)", sorted(binned()))

    # An opened picture with Share over it, and its control: Share closed by Esc, Delete bins that one picture.
    drive(f)
    photos("photos:menu:view:all")
    at = U.wait_target(p, "photos:tile:0")
    p.mouse.dblclick(at[0], at[1])
    U.wait_target(p, "viewer:bin")
    time.sleep(1.0)
    U.click_target(p, "viewer:share", settle=1.5)
    beside("viewer-share")
    key("Delete")
    time.sleep(2.0)
    check(not set(pics) & binned(), "an opened picture, Share window open: Delete does not bin the picture", sorted(binned()))
    key("Escape")
    time.sleep(0.8)
    now = U.targets(p)
    check("share:dialog" not in now and "viewer:bin" in now, "Esc closes the Share window, the picture stays open")
    key("Delete")
    time.sleep(2.5)
    check(len(set(pics) & binned()) == 1, "control: Share closed, Delete bins the opened picture", sorted(binned()))

    drive(f)
    photos("photos:menu:view:all")
    U.wait_target(p, "photos:tile:0")
    key("ctrl+a", "Delete")
    time.sleep(2.5)
    check(set(pics) <= binned(), "control: Ctrl+A, Delete in All photos bins the pictures", sorted(binned()))
    check(not set(f) & binned(), "and no file of Drive", sorted(binned()))

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
sys.exit(1 if FAILS else 0)
