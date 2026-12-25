#!/usr/bin/env python3
"""Card 539, Photos: Ctrl+Z at once after starring or turning 60 pictures; Undo beside "Rotated left" after something else was
starred; and the Undo of a big delete's bar while the message about a star is up. Real keys and clicks; the SERVER is asked what is so.
SBK_BROWSER=chromium|firefox. Exit 1 on any FAIL, 3 (INVALID) when the start could not be made."""
import io, json, os, sys, time
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
N = 60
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

    def snap(name): s.shot(f"card539-photos-{B}-{name}")
    # ---- Photos
    with U.setup_phase("pictures"):
        pics = make("Pics539")
        for i in range(N):
            put(pics, f"p539-{i:03}.jpg", picture(i), "image/jpeg")
        api.post(f"{base}/api/photos/enable?folder={quote(me)}")
        rows = lambda: [x for x in got("photos?all=1").get("photos") or [] if x["folder"] == pics]
        assert wait(lambda: sum(x.get("state") == "ready" for x in rows()) == N, 240)
        ids = {x["id"] for x in rows()}
        stars = lambda: {x["id"] for x in got("files")["files"] if x["folder"] == pics and x["starred"]}
        turned = lambda: {x["id"]: (x.get("edited"), x.get("orientation"), x.get("width"), x.get("height")) for x in rows()}
        old = sorted(ids)[:3]
        for i in old:
            assert api.post(f"{base}/api/files/{i}/star", data='{"on":true}', headers={"content-type": "application/json"}).status == 200
        assert stars() == set(old), stars()
        plain = turned()
        s.goto("/?app=photos&test")
        photos = lambda: home().get("photos") or {}
        U.click_target(p, f"photos:tree:row:{me}", settle=1.0)
        assert wait(lambda: photos().get("count") == N and "photos:tile:0" in U.targets(p)), photos().get("count")
        ticked = lambda: len((photos().get("albums") or {}).get("selected") or [])

    def all_():
        quiet(); p.keyboard.press("Control+a")
        assert wait(lambda: ticked() == N, 15), ticked()
        time.sleep(0.4)

    def rightmenu(word):
        x, y = U.targets(p)["photos:tile:0"][:2]
        p.mouse.click(x, y, button="right"); time.sleep(0.8)
        have = [k for k in U.targets(p) if k.lower() == word]
        assert have, (word, sorted(U.targets(p)))
        return U.targets(p)[have[0]][:2]

    with U.setup_phase("choose"):
        all_()
        snap("chosen")
        x, y = rightmenu("favourite")
    p.mouse.click(x, y)
    p.keyboard.press("Control+z")
    time.sleep(2)
    seen = still(stars)
    check(f"Photos: star {N} (3 were starred before), Ctrl+Z at once", seen == set(old), f"{len(seen)} starred, of the 3 before {len(seen & set(old))}")
    with U.setup_phase("control star"):
        if ticked() != N: all_()
        x, y = rightmenu("favourite")
    p.mouse.click(x, y); time.sleep(3)
    check("control: the stars themselves", still(stars) == ids, len(stars()))
    p.keyboard.press("Control+z"); time.sleep(3); still(stars)

    with U.setup_phase("turn"):
        if ticked() != N: all_()
        x, y = rightmenu("rotate left")
    p.mouse.click(x, y)
    p.keyboard.press("Control+z")
    time.sleep(0.3)
    print("just after:", {k: home().get(k) for k in ("note", "undoQueued", "undoing")}, flush=True)
    snap("turn-waits")
    time.sleep(3)
    seen = still(turned)
    print("before", list(plain.values())[0], "after", list(seen.values())[0], flush=True)
    check(f"Photos: turn {N}, Ctrl+Z at once", seen == plain, f"{sum(seen[i] == plain[i] for i in ids)} of {N} as before")
    with U.setup_phase("control turn"):
        if ticked() != N: all_()
        x, y = rightmenu("rotate left")
    p.mouse.click(x, y); time.sleep(6)
    seen = still(turned)
    check("control: the turn itself", all(seen[i] != plain[i] for i in ids), f"{sum(seen[i] != plain[i] for i in ids)} of {N} changed; {list(seen.values())[0]}")
    p.keyboard.press("Control+z"); time.sleep(6); still(turned)

    # Turn many, then star one; the note that ends up there says "Rotated left  Undo": click it.
    with U.setup_phase("note"):
        if ticked() != N: all_()
        base_stars, base_turn = stars(), turned()
        x, y = rightmenu("rotate left")
    # The turns wait at the network until the star is set, so that it really comes in between.
    held, holding = [], [True]
    p.route("**/api/photos/rotate/*", lambda r: held.append(r) if holding[0] else r.continue_())
    p.mouse.click(x, y)
    wait(lambda: p.wait_for_timeout(50) or len(held) > 0, 10)
    p.mouse.click(*U.targets(p)["photos:tile-star:0"][:2])
    wait(lambda: stars() != base_stars, 5)
    print("turns held back:", len(held), flush=True)
    holding[0] = False
    for r in held:
        r.continue_()
    said = wait(lambda: "Rotated" in json.dumps(photos()), 20)
    starred = stars()
    check("control: one picture was starred or unstarred after the turn began", len(starred ^ base_stars) == 1, len(starred ^ base_stars))
    print("note:", said, flush=True)
    snap("turn-star-note")
    if "message:undo" in U.targets(p):
        U.click_target(p, "message:undo"); time.sleep(6)
        a, b = still(stars), still(turned)
        check("Photos: Undo beside the turn's note undoes the turn and not the star", b == base_turn and a == starred, f"{sum(b[i] == base_turn[i] for i in ids)} of {N} turned back; {len(a ^ starred)} stars changed by it")
    else:
        check("Photos: Undo beside the turn's note undoes the turn and not the star", False, "no Undo on the note")

    # A big delete, then a star: the message about the star must leave the bar's own Undo in reach.
    time.sleep(9)
    with U.setup_phase("all but one"):
        all_()
        x, y = U.targets(p)["photos:tile:0"][:2]
        p.keyboard.down("Control"); p.mouse.click(x, y); p.keyboard.up("Control")
        assert wait(lambda: ticked() == N - 1, 8), ticked()
        had = stars()
    p.keyboard.press("Delete")
    assert wait(lambda: "job-bar:undo" in U.targets(p) and photos().get("count") == 1, 20)
    print("undo at", U.targets(p)["job-bar:undo"], flush=True)
    t = U.targets(p); (tx, ty), (sx, sy) = t["photos:tile:0"][:2], t["photos:tile-star:0"][:2]
    p.mouse.click(sx, sy); time.sleep(0.8)
    t = U.targets(p)
    print("cover", {k: t.get(k) for k in ("job-bar", "job-bar:undo", "message-bar", "message:undo")}, "stars", len(stars()), flush=True)
    snap("photos-cover")
    check("Photos: the bar's Undo and the star's message are both there", "job-bar:undo" in t and "message-bar" in t, sorted(k for k in t if "bar" in k))
    if "job-bar:undo" in t:
        # The starred pictures in the Bin come back with their stars; the one left was clicked on its star.
        (left,) = [i for name, i in there(pics).items() if name.endswith(".jpg")]; want = had ^ {left}
        x, y = t["job-bar:undo"][:2]; n0 = len(binned())
        p.mouse.click(x, y); time.sleep(5)
        check("Photos: a click on the bar's Undo with the star's note up", len(still(binned)) == 0 and stars() == want, f"bin {n0} -> {len(binned())}, {len(stars())} starred, {len(stars() ^ want)} not as expected")

print(f"RESULT {B}: {len(FAILS)} failed", FAILS)
sys.exit(1 if FAILS else 0)
