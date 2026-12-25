#!/usr/bin/env python3
"""Card 539: Ctrl+Z during a delete of 120 files, or right after it, brings back those 120 and nothing else.
Real keys on the real page, in Drive and in Photos; what is there and what is in the Bin is asked of the SERVER.
One file (and one picture) was deleted earlier: it has to stay in the Bin until Undo is pressed again.
SBK_BROWSER=chromium|firefox. Exit 1 on any FAIL, 3 (INVALID) when the start could not be made."""
import io, os, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N = 120
FAILS = []


def picture(i):
    from PIL import Image
    b = io.BytesIO()
    Image.effect_noise((60, 40), 60).resize((240, 160)).convert("RGB").rotate(i).save(b, "JPEG", quality=70)
    return b.getvalue()


with session(browser=B, verify_theme=False, fresh_user=True) as s:
    p, base, me = s.page, s.base, s.user
    api = p.context.request

    def wait(fn, secs=40):
        end = time.time() + secs
        while time.time() < end:
            v = fn()
            if v:
                return v
            time.sleep(0.25)
        return None

    def got(path):
        r = api.get(f"{base}/api/{path}")
        assert r.status == 200, (path, r.status)
        return r.json()

    def binned(): return sorted(x["name"] for x in got("bin"))
    def there(folder): return {x["name"]: x["id"] for x in got("files")["files"] if x["folder"] == folder}
    def home(): return U.home(p)

    def put(folder, name, data, kind):
        r = api.post(f"{base}/api/files?folder={quote(folder)}&name={name}&as_is=1", data=data, headers={"content-type": kind})
        assert r.status in (200, 201), (r.status, r.text()[:200])

    def make(name):
        return api.post(f"{base}/api/folders?path={quote(me)}&name={name}").json()["path"]

    def still(fn):
        """`fn`'s answer once it is the same for two seconds."""
        last, since = fn(), time.time()
        while time.time() - since < 2:
            time.sleep(0.3)
            now = fn()
            if now != last:
                last, since = now, time.time()
        return last

    def check(what, ok, said):
        print(("PASS " if ok else "FAIL ") + f"[{B}] {what}: {said}", flush=True)
        if not ok:
            FAILS.append(what)

    def quiet(): p.mouse.move(640, 880)

    def compare(what, folder, before, in_bin):
        """The folder holds exactly the files (and ids) it had; exactly `in_bin` is in the Bin."""
        # While the job runs both change: read them once they stand still, but not before anything began.
        time.sleep(1.5)
        seen = still(lambda: (there(folder), binned()))
        back = sum(1 for n, i in before.items() if seen[0].get(n) == i)
        check(what, seen == (before, in_bin), f"{back} of {len(before)} there again as they were, {len(seen[0])} in the folder; in the Bin {len(seen[1])}: {seen[1][:3]}")

    def put_back(keep):
        """For the next case, whatever this one did: only `keep` is in the Bin."""
        for x in got("bin"):
            if x["name"] not in keep:
                r = api.post(f"{base}/api/bin/restore?name={quote(x['name'])}&expect={quote(x['original'])}")
                assert r.status == 200, (r.status, r.text()[:200])
        assert binned() == keep, binned()[:4]

    # ---- Drive
    with U.setup_phase("files"):
        fol = make("Judge539")
        for i in range(N):
            put(fol, f"c539-{i:03}.txt", b"file %d" % i, "text/plain")
        put(fol, "a-earlier.txt", b"earlier", "text/plain")
        all_ = there(fol)
        assert len(all_) == N + 1, len(all_)

    def drive():
        """The folder open, nothing chosen, the keys going to the list."""
        s.goto(f"/?test&dir={quote(fol)}")
        assert wait(lambda: len(home().get("files") or []) == len(there(fol)) and not home().get("loading")), "the folder is not listed"
        quiet()
        time.sleep(0.8)

    def chosen(n):
        """Ctrl+A chose all `n`, asked of the page."""
        p.keyboard.press("Control+a")
        return wait(lambda: home().get("selected") == n, 10)

    with U.setup_phase("one deleted before"):
        drive()
        U.click_target(p, "item:a-earlier.txt")
        p.keyboard.press("Delete")
        assert wait(lambda: binned() == ["a-earlier.txt"]), binned()
        before = there(fol)
        assert len(before) == N
        time.sleep(1)

    with U.setup_phase("all chosen"):
        assert chosen(N), ("chosen", home().get("selected"))
    p.keyboard.press("Delete")
    p.keyboard.press("Control+z")
    time.sleep(0.15)
    print("just after the keys:", {k: home().get(k) for k in ("note", "undoQueued", "undoing", "batch")}, flush=True)
    s.shot(f"c539-{B}-drive-waits")
    compare(f"Drive: Delete of {N}, Ctrl+Z at once", fol, before, ["a-earlier.txt"])
    p.keyboard.press("Control+z")
    time.sleep(1.5)
    seen = still(lambda: (len(there(fol)), binned()))
    check("Drive: the next Ctrl+Z is for the file deleted before", seen == (N + 1, []), f"{seen[0]} in the folder, in the Bin {len(seen[1])}")
    s.shot(f"c539-{B}-drive-back")

    with U.setup_phase("the same start again"):
        put_back(["a-earlier.txt"] if "a-earlier.txt" in binned() else [])
        if "a-earlier.txt" not in binned():
            i = there(fol)["a-earlier.txt"]
            assert api.delete(f"{base}/api/files/{i}").status == 200
        before = there(fol)
        assert len(before) == N, len(before)
        drive()
        assert chosen(N)
    p.keyboard.press("Delete")
    gone = wait(lambda: len(binned()) == N + 1 and (home().get("batch") or {}).get("state") == "done")
    check("control: the delete itself", bool(gone), f"in the Bin {len(binned())}, in the folder {len(there(fol))}")
    # Somebody takes one of the names meanwhile: that file is not written over.
    put(fol, "c539-007.txt", b"a new file with the old name", "text/plain")
    p.keyboard.press("Control+z")
    time.sleep(1.5)
    end = still(lambda: (there(fol), binned()))
    new = end[0].get("c539-007.txt")
    text = api.get(f"{base}/api/files/{new}").body() if new else b""
    ok = end[1] == ["a-earlier.txt"] and len(end[0]) == N + 1 and text == b"a new file with the old name" and before["c539-007.txt"] in end[0].values()
    check(f"Drive: Ctrl+Z right after the delete of {N}, one name taken since", ok, f"{len(end[0])} in the folder, in the Bin {end[1][:3]}, the new file reads {text[:30]!r}")
    p.keyboard.press("Control+z")
    time.sleep(3)
    check("Drive: the next Ctrl+Z does nothing (the page was loaded after the older delete)", still(lambda: (there(fol), binned())) == end, f"in the Bin {binned()[:3]}, in the folder {len(there(fol))}")

    # ---- Photos
    with U.setup_phase("pictures"):
        put_back([])
        pics = make("Pics539")
        for i in range(N + 1):
            put(pics, f"p539-{i:03}.jpg", picture(i), "image/jpeg")
        api.post(f"{base}/api/photos/enable?folder={quote(me)}")
        ready = lambda: sum(x.get("state") == "ready" for x in got("photos?all=1").get("photos") or [])
        assert wait(lambda: ready() >= N + 1, 240), ("the pictures never got ready", ready())
        s.goto("/?app=photos&test")
        photos = lambda: home().get("photos") or {}
        U.click_target(p, f"photos:tree:row:{me}", settle=1.0)
        assert wait(lambda: photos().get("count") == N + 1 and "photos:tile:0" in U.targets(p)), photos().get("count")
        t = U.targets(p)
        (x, y), (sx, sy) = t["photos:tile:0"][:2], t["photos:tile-star:0"][:2]
        p.mouse.click(sx - 2, 2 * y - (sy + 18) + 16)
        ticked = lambda: len((photos().get("albums") or {}).get("selected") or [])
        assert wait(lambda: ticked() == 1, 10), ticked()
        p.keyboard.press("Delete")
        assert wait(lambda: len(binned()) == 1), binned()
        one = binned()
        assert wait(lambda: photos().get("count") == N), photos().get("count")
        before = there(pics)
        assert len(before) == N
        quiet()
        time.sleep(1)
        p.keyboard.press("Control+a")
        assert wait(lambda: ticked() == N, 15), ticked()
    p.keyboard.press("Delete")
    p.keyboard.press("Control+z")
    time.sleep(0.15)
    print("just after the keys:", {k: home().get(k) for k in ("note", "undoQueued", "undoing", "batch")}, flush=True)
    s.shot(f"c539-{B}-photos-waits")
    compare(f"Photos: Delete of {N}, Ctrl+Z at once", pics, before, one)
    shown = wait(lambda: photos().get("count") == N, 30)
    check("Photos: the page shows them again", bool(shown), photos().get("count"))
    s.shot(f"c539-{B}-photos-back")

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
sys.exit(1 if FAILS else 0)
