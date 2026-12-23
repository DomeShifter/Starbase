#!/usr/bin/env python3
"""Card 350 browser check: a long Bin and a long "Add photos" window draw only what is on screen, and still work.
Run per browser with the shared browser kit (SBK_BROWSER=chromium|firefox).
Seed: ada bins 240 files, and has 240 pictures with one of them in an album. Real wheel, scroll bar drag, clicks and
Escape. What was restored, deleted or added is read from the server. Exit 1 on any FAIL."""
import io, json, os, sys
from concurrent.futures import ThreadPoolExecutor
from urllib.parse import quote
import starbase_ui as U
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
N = 240
FAILS = []


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def state(p):
    p.wait_for_function("window.starsheets", timeout=180_000)
    return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}


def home(p): return state(p).get("home") or {}
def targets(p): return state(p).get("targets") or {}
def drawn(p, pre): return {k[len(pre):]: v for k, v in targets(p).items() if k.startswith(pre)}
def picker(p): return ((home(p).get("photos") or {}).get("pick") or {}).get("picker") or {}


def wait(p, fn, secs=40):
    for _ in range(int(secs / 0.4)):
        v = fn()
        if v:
            return v
        p.wait_for_timeout(400)
    return None


def still(p, name):
    """Where a target is, once it has stopped moving (the side menu grows while its answers come in)."""
    was = targets(p).get(name); p.wait_for_timeout(700)
    return was if was and was == targets(p).get(name) else None


def click(p, name):
    tg = wait(p, lambda: still(p, name), 30)
    if check(bool(tg), f"target {name} is drawn", sorted(targets(p))[:12] if not tg else ""):
        p.mouse.move(*tg[:2]); p.wait_for_timeout(300); p.mouse.click(*tg[:2]); p.wait_for_timeout(900)
    return bool(tg)


def wheel(p, at, y, times):
    p.mouse.move(*at)
    for _ in range(times):
        p.mouse.wheel(0, y); p.wait_for_timeout(60)
    p.wait_for_timeout(900)


def drag_bar(p, xs, top, foot, moved):
    """Drags the scroll bar's handle from the top to the foot; the bar is a few points wide, so each x is tried."""
    for x in xs:
        p.mouse.move(x, top + 8); p.wait_for_timeout(300); p.mouse.down(); p.wait_for_timeout(100)
        p.mouse.move(x, (top + foot) / 2, steps=8); p.mouse.move(x, foot, steps=8); p.mouse.up(); p.wait_for_timeout(900)
        if moved():
            return True
    return False


def jpeg(i):
    from PIL import Image
    buf = io.BytesIO(); exif = Image.Exif()
    exif[0x8769] = {0x9003: f"2024:05:{1 + i // 24:02} {i % 24:02}:00:00"}
    Image.new("RGB", (240, 160), (40 + i * 7 % 200, 40 + i * 13 % 200, 40 + i * 29 % 200)).save(buf, "JPEG", exif=exif.tobytes())
    return buf.getvalue()


def main():
    b = os.environ.get("SBK_BROWSER") or "chromium"
    with session(browser=b, verify_theme=False) as s:
        with U.setup_phase("seed and open"):
            own = s.owner_ctx(); tag = s.unique("c350")
            get = lambda path: own.request.get(s.base + path).json()

            def put(name, data):
                r = own.request.post(s.base + f"/api/files?folder=ada&name={quote(name)}&as_is=1", data=data)
                assert r.status in (200, 201), (r.status, r.text())
                return r.json()["id"]

            assert own.request.delete(s.base + "/api/bin").status == 200  # a throwaway test server
            for i in range(N):
                assert own.request.delete(s.base + f"/api/files/{put(f'{tag}-{i:03}.txt', b'x')}").status == 200
            names = [x["name"] for x in get("/api/bin")]
            assert len(names) == N, len(names)
            for i in range(N):
                put(f"{tag}-p{i:03}.jpg", jpeg(i))
            photos = lambda: [x["id"] for x in get("/api/photos?all=1&sort=taken&desc=1")["photos"]]
            c = s.browser.new_context(color_scheme="dark", viewport={"width": 1300, "height": 900})
            c.add_init_script(_store_js(True)); _login(c, s.base, "ada", "adapassword")
            p = c.new_page()
            assert wait(p, lambda: len(photos()) >= N, 180), "the pictures were not indexed"
            for al in get("/api/photos/albums")["albums"]:
                own.request.post(s.base + f"/api/photos/albums/{al['id']}/delete", data={})
            first = photos()[0]
            r = own.request.post(s.base + "/api/photos/albums", headers=J, data=json.dumps({"name": tag, "files": [first]}))
            assert r.ok, r.text()
            thumbs = set()
            p.on("response", lambda r: thumbs.add(r.url.split("/thumb/")[1].split("/")[0]) if "/api/photos/thumb/" in r.url and r.ok else None)
            s.goto("/?test", page=p)

        def shot(n):
            f = os.path.join(s.shots, f"c350-{b}-{n}.png"); p.screenshot(path=f); print("shot", f, flush=True)

        # On show = inside the list's part of the page: a version that draws every row names those below it too.
        rows = lambda: {k: v for k, v in drawn(p, "bin:restore:").items() if 180 < v[1] < 895}
        click(p, "drive:bin")
        check(wait(p, lambda: names[0] in rows()), "the Bin opens on its first row", list(rows())[:3])
        check(5 < len(rows()) and len(drawn(p, "bin:restore:")) < 60, "only a screenful of rows is drawn", len(drawn(p, "bin:restore:")))
        check(len((home(p).get("bin") or {}).get("names") or []) == N, "the page still holds the whole list")
        wheel(p, (700, 600), 400, 3)
        mid = rows()
        check(names[0] not in mid and len(mid) > 5, "the wheel scrolls", list(mid)[:3]); shot("bin-middle")
        wheel(p, (700, 600), -4000, 6)
        check(names[0] in rows(), "and back to the top")
        x = drawn(p, "bin:purge:")[names[0]][0]; y0 = rows()[names[0]][1] - 23
        check(drag_bar(p, [x + d for d in (98, 95, 101)], y0, 898, lambda: names[-1] in rows()), "the scroll bar reaches the last row", list(rows())[-3:])
        shot("bin-end")
        click(p, f"bin:purge:{names[-1]}")
        q = (home(p).get("bin") or {}).get("question") or ["", ""]
        check(names[-1] in q[1], "Delete forever asks about the last row", q)
        p.keyboard.press("Escape"); p.wait_for_timeout(700)
        check((home(p).get("bin") or {}).get("question") is None, "Escape closes the question")
        left = lambda: [x["name"] for x in get("/api/bin")]
        check(len(left()) == N, "nothing was deleted")
        click(p, f"bin:restore:{names[-1]}")
        check(wait(p, lambda: names[-1] not in left()) and len(left()) == N - 1, "Restore took the last row out of the Bin", len(left()))
        check(wait(p, lambda: names[-2] in rows() and names[-1] not in rows()), "the list ends one row earlier")
        click(p, f"bin:purge:{names[-2]}"); click(p, "bin_purge:ok")
        check(wait(p, lambda: names[-2] not in left()) and left() == names[:-2], "Delete forever took that row only", len(left()))
        click(p, "drive:head:action" if targets(p).get("drive:head:action") else "bin:empty")
        q = (home(p).get("bin") or {}).get("question") or ["", ""]
        check(q[1].startswith(f"{N - 2} items "), "Empty bin asks about the whole list", q)
        click(p, "bin_purge:ok")
        check(wait(p, lambda: left() == []), "and empties it (the server accepts what was shown)", len(left()))

        s.goto("/?test", page=p); wait(p, lambda: "drive:bin" in targets(p))
        got = p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))"); p.wait_for_timeout(2000)
        check(wait(p, lambda: "Albums" in targets(p) or "tab-Albums" in targets(p)), "Photos opens", got)
        click(p, "Albums" if "Albums" in targets(p) else "tab-Albums")
        card = wait(p, lambda: next((t for t in targets(p) if t.startswith("album-card:") and t != "album-card:Favourites"), None))
        click(p, card or "album-card:")
        click(p, "pill-Add photos")
        every = lambda: {int(k): v for k, v in drawn(p, "picker:tile:").items()}
        wait(p, lambda: len(picker(p).get("ids") or []) >= N)  # "Loading" above the grid is gone, the grid has moved up
        first_at = wait(p, lambda: still(p, "picker:tile:0")) or [0, 0]
        tiles = lambda: {k: v for k, v in every().items() if first_at[1] - 52 < v[1] < first_at[1] + 368}
        check(wait(p, lambda: 0 in tiles() and len(picker(p).get("ids") or []) >= N), "Add photos lists the pictures", len(picker(p).get("ids") or []))
        shot("add-photos")
        if not first_at[0]:
            print("SBK result FAIL", FAILS, flush=True); sys.exit(1)
        ids = picker(p)["ids"]; last = len(ids) - 1
        check(12 < len(every()) < 80, "only a windowful of pictures is drawn", len(every()))
        t0 = first_at; over = (t0[0] + 160, t0[1] + 160)
        # Other pictures of the account (the shared base may hold some) can push ours below the first windowful.
        for _ in range(12):
            if ids.index(first) in tiles(): break
            wheel(p, over, 100, 1)
        # Only a picture that was really clicked says that it can't be chosen.
        check(click(p, f"picker:tile:{ids.index(first)}") and picker(p).get("chosen") == [], "a picture in the album can't be chosen")
        wheel(p, over, -4000, 2)
        wheel(p, over, 300, 4)
        check(0 not in tiles(), "the wheel scrolls the pictures", sorted(tiles())[:3])
        wheel(p, over, -4000, 5)
        check(0 in tiles(), "and back to the top")
        check(ids[last] not in thumbs, "control: the last preview has not been asked for yet")
        check(drag_bar(p, [t0[0] + 376 + d for d in (8, 12, 16, 20, 4)], t0[1] - 52, t0[1] + 440, lambda: last in tiles()), "the scroll bar reaches the last picture", sorted(tiles())[-3:])
        check(wait(p, lambda: ids[last] in thumbs), "the last picture's preview comes")
        p.wait_for_timeout(1500); shot("add-photos-end")
        click(p, f"picker:tile:{last}")
        check(picker(p).get("chosen") == [ids[last]] and picker(p).get("add") == "Add 1", "the last picture is chosen", picker(p).get("chosen"))
        shot("add-photos-chosen")
        click(p, "Add 1")
        album = lambda: get("/api/photos/albums")["albums"][0]
        check(wait(p, lambda: album()["count"] == 2) and ids[last] in album()["files"], "and it is in the album", album()["count"])
        click(p, "pill-Add photos")
        check(wait(p, lambda: picker(p).get("album")), "Add photos opens again")
        p.keyboard.press("Escape"); p.wait_for_timeout(700)
        check(not picker(p), "Escape closes it")
        c.close()
    print("SBK result", "FAIL" if FAILS else "PASS", FAILS, flush=True)
    sys.exit(1 if FAILS else 0)


main()
