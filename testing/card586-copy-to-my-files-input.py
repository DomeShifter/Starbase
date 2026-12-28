#!/usr/bin/env python3
"""Card 586: "Copy to my files" in Photos, with real clicks and two people. sam shares a folder with bob (to look at) and an album; both are in
one drive. bob copies: the tick row's button, the right-click menu, the open picture's menu; into a folder he picks, and again (they are there
already: the question, Esc, Skip, Copy anyway); one picture sam locks between the ticking and the copying; a folder sam takes back while it is
copied; a reload in between. What lies in bob's folder is read from the server each time, and what was sent.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card586-copy-to-my-files-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (a seed or a control that fails)."""
import json, os, secrets, struct, sys, time, zlib
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS, MANY = [], 150
SKY = [(126, 178, 231), (245, 180, 122), (157, 199, 215), (184, 166, 217), (245, 215, 140), (143, 185, 168), (232, 160, 160)]
HILL = [(78, 125, 72), (139, 89, 58), (200, 175, 128), (74, 85, 116), (94, 143, 106), (60, 92, 80), (107, 74, 94)]


def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, "" if ok else str(d)[:400], flush=True)
    if not ok: FAILS.append(what)
    return bool(ok)


def invalid(why): print("INVALID: " + why, flush=True); sys.exit(3)


def control(ok, what, d=""):
    if not ok: invalid(f"{what}: {str(d)[:300]}")
    print("CONTROL " + what, flush=True)


def wait(fn, secs=40):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v: return v
        except Exception: pass
        time.sleep(0.3)
    return None


def state(p): return json.loads(p.evaluate("async () => await starsheets.wait(starsheets.state())")).get("ok") or {}
def targets(p): return state(p).get("targets") or {}
def photos(p): return (state(p).get("home") or {}).get("photos") or {}
def shared(p): return photos(p).get("shared") or {}
def names(p): return sorted(shared(p).get("photos") or [])


def head(p):
    def find(v):
        if isinstance(v, dict):
            if "switch" in v and "nav" in v: return v
            for x in v.values():
                r = find(x)
                if r: return r
        return None
    return find(state(p).get("home") or {}) or {}


def click(p, name, **kw):
    t = wait(lambda: targets(p).get(name), 15)
    if not check(t, f"{name} is on the page", sorted(k for k in targets(p) if k.startswith(("photos:", "shared:")))[:60]): return False
    p.mouse.move(*t[:2]); time.sleep(0.2); p.mouse.click(*t[:2], **kw); time.sleep(0.6)
    return True


def png(n, pad=0):
    """A made-up landscape: sky, a sun and two hills; `pad` bytes more, that a copy takes its time."""
    w, h = (300, 200) if n % 3 else (200, 200)
    sky, hill = SKY[n % 7], HILL[n % 7]
    rows = []
    for y in range(h):
        row = bytearray(b"\0")
        for x in range(w):
            top = min(h * 0.4 + abs(x - w * 0.3) * 0.8, h * 0.55 + abs(x - w * 0.75) * 0.6)
            sun = (x - w * 0.75) ** 2 + (y - h * 0.25) ** 2 < 300
            row += bytes(hill if y > top else (250, 245, 230) if sun else sky)
        rows.append(bytes(row))
    def ch(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    raw = b"".join(rows)
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"tEXt", f"n\0{n}-{secrets.token_hex(4)}".encode()) + (ch(b"paDd", os.urandom(pad)) if pad else b"") + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b"")


def copies(p): return (state(p).get("home") or {}).get("copies") or {}
def bars(p, k): return copies(p).get(k) or []
def ended(p): return (bars(p, "ended") or [{}])[0]


def main():
    with session(browser=B, verify_theme=False) as s:
        ada, run = s.owner_ctx(), secrets.token_hex(3)
        def req(ctx, m, path, want=(200, 201), **kw):
            r = getattr(ctx.request, m)(s.base + path, **kw)
            if want and r.status not in want: invalid(f"seed {m} {path}: {r.status} {r.text()[:200]}")
            return r
        def post(ctx, path, body): return req(ctx, "post", path, headers=J, data=json.dumps(body)).json()
        who, pw = {}, {}
        for n in ("sam", "bob"):
            who[n], pw[n] = f"{n}{run}", "sbk-" + secrets.token_hex(6)
            post(ada, "/api/users", {"username": who[n], "name": n.title(), "password": pw[n]})
        def signed_in(n, dark=True, size=(1200, 800)):
            c = s.browser.new_context(color_scheme="dark" if dark else "light", viewport={"width": size[0], "height": size[1]})
            c.add_init_script(_store_js(dark)); _login(c, s.base, who[n], pw[n])
            return c
        sam, bob = signed_in("sam"), signed_in("bob")
        for c in (sam, bob): req(c, "get", "/api/files")
        n = [0]
        def folder(c, parent, name): req(c, "post", f"/api/folders?path={quote(parent, safe='')}&name={quote(name)}"); return f"{parent}/{name}"
        def pic(c, where, name, pad=0):
            n[0] += 1
            req(c, "post", f"/api/files?folder={quote(where, safe='')}&name={name}&as_is=1", data=png(n[0], pad))
        lake = folder(sam, who["sam"], "Lake"); many = folder(sam, who["sam"], "Many"); hidden = folder(sam, who["sam"], "ZZPRIVATE")
        for i in range(5): pic(sam, lake, f"lake{i}.png")
        pic(sam, lake, "zzlocked.png"); pic(sam, hidden, "party.png")
        for i in range(MANY): pic(sam, many, f"many{i:03}.png", 1_000_000)
        keep = folder(bob, who["bob"], "Keepsakes"); pic(bob, keep, "own.png")
        for c, u in ((sam, "sam"), (bob, "bob")): req(c, "post", f"/api/photos/enable?folder={who[u]}", want=None)
        def ids(): return {p["name"]: p["id"] for p in req(sam, "get", "/api/photos?all=1", want=None).json().get("photos") or []}
        control(wait(lambda: len(ids()) == MANY + 7, 90), "sam's pictures are read", len(ids()))
        file = ids()
        def share(path, role): post(sam, f"/api/folders/sharing?path={quote(path)}", {"people": {who["bob"]: role}})
        share(lake, "view"); share(many, "view")
        album = post(sam, "/api/photos/albums", {"name": "Party", "files": [file["party.png"]]})["id"]
        post(sam, f"/api/photos/albums/{who['sam']}/{album}/members", {"members": [[who["bob"], "viewer"]]})
        d = post(sam, "/api/drives", {"name": "Garden club"})
        req(sam, "put", f"/api/drives/{d['id']}/members", headers=J, data=json.dumps({"members": [[who["sam"], "manager"], [who["bob"], "viewer"]], "version": d.get("version")}))
        for i in range(2): pic(sam, "+" + d["id"], f"garden{i}.png")
        def got(q): return sorted(p["name"] for p in req(bob, "get", f"/api/photos?{q}", want=None).json().get("photos") or [])
        control(wait(lambda: len(got("shared=with_me")) == MANY + 7 and got("shared=drives") == ["garden0.png", "garden1.png"], 90), "the server lists what is shared", len(got("shared=with_me")))
        def inside(path): return sorted(f["name"] for f in req(bob, "get", "/api/files").json()["files"] if f["folder"] == path)
        def raw(c, i): return req(c, "get", f"/api/files/{i}/raw", want=None)

        def page(c):
            p = c.new_page(); s.goto("/?test", page=p)
            p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
            return p
        p = page(bob)
        sent = []
        p.on("request", lambda r: sent.append((r.method, r.url, r.post_data)) if "/api/files/batch" in r.url and r.method == "POST" else None)
        def shot(what):
            p.mouse.move(1190, 420); time.sleep(0.5); s.shot(f"copy-{B}-{what}", page=p)
        def tree(row): return click(p, f"photos:tree:row:{row}")
        control(wait(lambda: targets(p).get("photos:tree:row:h:shared")), "the side menu is there", sorted(targets(p))[:40])
        def open_folder(path):
            p.evaluate("async (f) => await starsheets.wait(starsheets.run('home:photos:folder', {path: f}))", path)
        def ticked(): return (head(p).get("selection") or {}).get("count")
        def all_ticked(count):
            p.mouse.move(700, 600); p.keyboard.press("Control+a")
            return check(wait(lambda: ticked() == count, 10), f"Ctrl+A ticks {count}", head(p).get("selection"))
        def window(): return copies(p).get("window")

        # 1. The open folder: tick two, copy into a folder picked in the window.
        tree("h:shared")
        if (head(p).get("switch") or {}).get("on") is not True: click(p, "photos:head:switch")
        control(wait(lambda: len(names(p)) == MANY + 7), "Shared with me lists everything", len(names(p)))
        all_ticked(MANY + 7)
        offered = [a["name"] for a in (head(p).get("selection") or {}).get("actions") or []]
        if not check(offered[:1] == ["copy-to-mine"], "Copy to my files is the first action", offered):
            print(f"{len(FAILS)} FAILED (the rest needs the button)", flush=True); sys.exit(1)
        shot("1-ticked")
        click(p, "photos:head:sel:copy-to-mine")
        check(wait(window, 10), "the window opens", copies(p))
        shot("2-window")
        p.keyboard.press("Escape")
        check(wait(lambda: window() is None, 10) and not sent and ticked() == MANY + 7, "Esc closes it: nothing copied, the ticks stay", (window(), sent, ticked()))
        p.keyboard.press("Escape"); wait(lambda: not ticked(), 10)

        # 2. The folder shared with me, opened. sam locks one after it was ticked.
        def lake_page():
            tree("h:shared")
            click(p, next(k for k in targets(p) if k.startswith("photos:tree:row:") and k.endswith("/Lake")) if any(k.endswith("/Lake") for k in targets(p)) else "shared:folder:0")
            return wait(lambda: head(p).get("title") == "Lake", 10)
        if (head(p).get("switch") or {}).get("on") is True: click(p, "photos:head:switch")
        control(lake_page(), "the folder is open", (head(p).get("title"), sorted(k for k in targets(p) if "shared" in k or "tree:row" in k)))
        all_ticked(6)
        post(sam, "/api/photos/locked/add", {"files": [file["zzlocked.png"]]})
        click(p, "photos:head:sel:copy-to-mine")
        check(wait(window, 10), "the window opens inside a shared folder too", copies(p))
        row = wait(lambda: next((k for k in targets(p) if k.startswith("photos:copy:") and "Keepsakes" in k), None), 5)
        control(row, "the window lists bob's folder", sorted(k for k in targets(p) if k.startswith("photos:copy")))
        click(p, row)
        check(wait(lambda: (window() or {}).get("in") == keep, 5), "it says Keepsakes", window())
        shot("3-window-folder")
        click(p, "photos:copy:main")
        check(wait(lambda: ended(p).get("title"), 30), "the bar tells the end", copies(p))
        check("5" in ended(p).get("title", "") and "1 couldn't be copied" in ended(p).get("detail", ""), "five copied, the one that was locked couldn't be, and it says so", ended(p))
        check(inside(keep) == [f"lake{i}.png" for i in range(5)] + ["own.png"], "they are in the folder", inside(keep))
        mine = {f["name"]: f["id"] for f in req(bob, "get", "/api/files").json()["files"] if f["folder"] == keep}
        check(raw(bob, mine["lake0.png"]).body() == raw(sam, file["lake0.png"]).body(), "a copy has the same bytes")
        check(not ticked(), "the ticks are gone", ticked())
        shot("4-ended")
        time.sleep(10)
        check(ended(p).get("title"), "a bar with something left out stays", copies(p))
        click(p, "copied-bar:close")
        check(wait(lambda: not bars(p, "ended"), 5), "until it is closed", copies(p))

        # 3. Again: they are there already. The question comes from the bar only; Esc answers nothing.
        def again(where=keep):
            all_ticked(5); click(p, "photos:head:sel:copy-to-mine")
            check(wait(lambda: (window() or {}).get("in") == where, 10), "the window opens in the last folder", window())
            click(p, "photos:copy:main")
            return check(wait(lambda: ended(p).get("action") == "Choose", 30), "already there: the bar asks", copies(p))
        tree("h:shared"); lake_page(); wait(lambda: len(names(p)) == 5 or photos(p), 5)
        again()
        check(copies(p).get("asking") is False, "no window opens by itself", copies(p))
        shot("5-asks")
        click(p, "copied-bar:choose"); check(wait(lambda: copies(p).get("asking"), 5), "Choose asks")
        shot("6-question")
        before = len(sent); p.keyboard.press("Escape")
        check(wait(lambda: copies(p).get("asking") is False, 5) and len(sent) == before and ended(p).get("action") == "Choose", "Esc answers nothing, the bar stays", (sent[before:], ended(p)))
        s.goto("/?test", page=p); p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
        check(wait(lambda: ended(p).get("action") == "Choose", 20), "after a reload it still asks", copies(p))
        click(p, "copied-bar:choose"); click(p, "copy-there:skip")
        check(wait(lambda: "skipped" in ended(p).get("detail", ""), 10), "Skip: says so", ended(p))
        check(len(inside(keep)) == 6, "nothing was added", inside(keep))
        check(ended(p).get("close") is False and wait(lambda: not bars(p, "ended"), 12), "nothing went wrong: that bar goes by itself", copies(p))
        lake_page(); again(); click(p, "copied-bar:choose"); click(p, "copy-there:again")
        check(wait(lambda: ended(p).get("title", "").startswith("5 pictures"), 30), "Copy anyway copies them", copies(p))
        check(len(inside(keep)) == 11 and "lake0 (2).png" in inside(keep), "with a name of their own", inside(keep))
        shot("7-all-well")
        click(p, "copied-bar:open")
        check(wait(lambda: head(p).get("title") == "Keepsakes", 10), "Open folder opens it", head(p).get("title"))
        check(wait(lambda: str(head(p).get("count") or "").startswith("11 "), 15), "and its head counts the copies", head(p).get("count"))
        shot("8-folder")
        check([a for a in sent if "there" not in a[1]][-1][1].endswith("/api/files/batch"), "Open folder sends nothing", sent[-1])

        # 4. The right-click menu and the open picture.
        lake_page(); time.sleep(1)
        t = wait(lambda: targets(p).get("photos:tile:0"), 10); control(t, "a picture to click", sorted(targets(p))[:60])
        p.mouse.click(*t[:2], button="right"); time.sleep(0.8); shot("9-menu")
        p.keyboard.press("Escape"); time.sleep(0.4); p.keyboard.press("Escape"); wait(lambda: not ticked(), 5)
        p.mouse.click(*t[:2]); check(wait(lambda: photos(p).get("viewer"), 10), "the picture opens")
        p.mouse.move(600, 300); p.mouse.move(640, 320)
        click(p, "viewer:more"); shot("10-viewer-menu")
        click(p, "viewer:more:copy-to-my-files")
        check(wait(window, 10), "the open picture's menu asks too", copies(p)); shot("11-viewer-window")
        click(p, "photos:copy:main")
        check(wait(lambda: ended(p).get("title"), 20), "and its bar shows over the picture", copies(p)); shot("12-viewer-bar")
        click(p, "copied-bar:close"); p.keyboard.press("Escape"); wait(lambda: not photos(p).get("viewer"), 10)

        # 5. Shared drives.
        tree("h:drives")
        if (head(p).get("switch") or {}).get("on") is not True: click(p, "photos:head:switch")
        check(wait(lambda: len(names(p)) == 2, 10), "the drive's pictures", names(p))
        all_ticked(2); click(p, "photos:head:sel:copy-to-mine"); wait(window, 10); click(p, "photos:copy:main")
        check(wait(lambda: ended(p).get("title", "").startswith("2 pictures"), 20) and "garden1.png" in inside(keep), "a drive's pictures are copied", (ended(p), inside(keep)))
        click(p, "copied-bar:open") if targets(p).get("copied-bar:open") else None

        # 6. Everything, the album's picture among them; sam takes the big folder back while it is copied.
        into = folder(bob, who["bob"], "Everything")
        s.goto("/?test", page=p); p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
        tree("h:shared")
        if (head(p).get("switch") or {}).get("on") is not True: click(p, "photos:head:switch")
        control(wait(lambda: len(names(p)) == MANY + 6), "the locked one is gone from the list", len(names(p)))
        all_ticked(MANY + 6); click(p, "photos:head:sel:copy-to-mine"); wait(window, 10)
        back = wait(lambda: targets(p).get("photos:copy:back"), 5)
        if back: click(p, "photos:copy:back")
        row = wait(lambda: next((k for k in targets(p) if k.startswith("photos:copy:") and "Everything" in k), None), 5)
        control(row, "the new folder is listed", sorted(k for k in targets(p) if k.startswith("photos:copy")))
        click(p, row); wait(lambda: (window() or {}).get("in") == into, 5)
        t = wait(lambda: targets(p).get("photos:copy:main"), 5); control(t, "Copy here is there")
        p.mouse.move(*t[:2]); p.mouse.click(*t[:2])
        # No pause here: the server is asked until some are copied.
        end, started = time.time() + 30, 0
        while time.time() < end and not started:
            p.wait_for_timeout(5)  # the page sends its request
            started = max([j["copied"] for j in req(bob, "get", "/api/files/batch").json() if j.get("state") == "running"] or [0])
        share(many, "remove")
        still = bars(p, "running"); shot("13-taken-back")
        check(wait(lambda: ended(p).get("title"), 60), "it ends", copies(p))
        time.sleep(1); there = inside(into); end = ended(p); shot("14-taken-back-end")
        control(started and 0 < len([x for x in there if x.startswith("many")]) < MANY, "it was taken back in the middle", (len(there), still))
        check(str(len(there)) in end.get("title", "").replace(",", ""), "the bar counts what is there", (end, len(there)))
        check("couldn't be copied" in end.get("detail", "") and "1 left out" in end.get("detail", ""), "and says what couldn't be, and what was left out", end)
        check(not any(x.startswith((".", "zz", "party")) for x in there), "no half file, nothing locked, nothing of the album", there[:9])
        click(p, "copied-bar:close"); time.sleep(1)
        s.goto("/?test", page=p); p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))"); time.sleep(4)
        check(not bars(p, "ended"), "closed is seen: not back after a reload", copies(p))

        # 7. In Drive, light: the bar of a copy that asks is there too.
        tree("h:shared"); lake_page(); again(into)
        c = signed_in("bob", False)
        r = c.request.post(s.base + "/api/me/settings", headers=J, data=json.dumps({"changes": {"scheme": {"v": "light", "t": int(time.time() * 1000)}}}))
        if r.status != 200: invalid(f"the colours can't be chosen: {r.status}")
        p = c.new_page(); s.goto("/?test", page=p)
        check(wait(lambda: ended(p).get("action") == "Choose", 20), "in Drive the bar asks too", copies(p))
        shot("15-drive-light"); click(p, "copied-bar:choose"); wait(lambda: copies(p).get("asking"), 5); shot("16-drive-light-question")

        # 8. The server hears the answer and its word is lost on the way back: the page asks no more. (The real server keeps `there_n`.)
        def lost(route): route.fetch(); route.fulfill(status=502, content_type="application/json", body='{"error": "no word"}')
        p.route("**/there", lost); click(p, "copy-there:skip")
        check(wait(lambda: copies(p).get("asking") is False and not bars(p, "ended"), 15), "a lost Skip: the bar asks no more, and nothing was copied, so it goes", copies(p))
        check(len([x for x in inside(into) if x.startswith("lake")]) == 5, "nothing was added", inside(into)[:12])
        p = page(bob); wait(lambda: targets(p).get("photos:tree:row:h:shared")); lake_page(); again(into)
        p.route("**/there", lost); click(p, "copied-bar:choose"); click(p, "copy-there:again")
        # The new copy may have ended before the page asks again (no bar): the words say where to look, never a refusal.
        look = "The connection was lost, so it isn't known whether copying began. Look in "
        def said(): return (state(p).get("home") or {}).get("error") or ""
        check(wait(lambda: said() == look + into.rsplit("/", 1)[-1] + ".", 10), "a lost Copy anyway: the page says where to look", said())
        check(wait(lambda: "lake4 (2).png" in inside(into), 30), "and the server copied them", inside(into)[:12])
        # The new copy has a bar only if it still ran when the page asked again; the old question is gone either way.
        time.sleep(8); check(not [b for b in bars(p, "ended") if b["action"] == "Choose"], "and the bar doesn't ask again", copies(p))
        check(copies(p).get("asking") is False and not [b for b in bars(p, "ended") if "already" in b["detail"]], "no question is left", copies(p))
        p.unroute("**/there")

        # 9. Two looks. A copy the server lost the thread of (pretended: a real job's status with what the server says then), and × on it.
        real = next(j for j in req(bob, "get", "/api/files/batch").json() if j["op"] == "copy")
        dead = {**real, "job": "job", "state": "failed", "message": "It stopped, and Starbase couldn't save that.", "can_cancel": True, "to_show": True,
            "folder": keep, "total": 12, "done": 4, "copied": 4, "there": [], "there_n": 0, "failed": [], "locked_left": 0}
        p = page(bob); cancels = []
        def say(v): return lambda route: route.fulfill(status=200, content_type="application/json", body=json.dumps(v))
        def cancelled(route): cancels.append(route.request.method); say({"ok": True})(route)
        p.route("**/api/files/batch", say([dead])); p.route("**/api/files/batch/job", say(dead)); p.route("**/api/files/batch/job/cancel", cancelled)
        p.reload(); wait(lambda: state(p).get("home"))
        check(wait(lambda: "unless you close this" in ended(p).get("detail", ""), 20), "a stopped copy says what closing does", copies(p))
        shot("17-stopped"); click(p, "copied-bar:close")
        check(wait(lambda: not bars(p, "ended") and cancels == ["POST"], 10), "closing it cancels it", (cancels, copies(p)))
        p.unroute_all()

        # A long way to a folder: Drive's Move window names the one it is in.
        deep = who["bob"]
        for name in ("Family pictures of every summer", "Holidays by the sea and the lake", "Garden through the four seasons"): deep = folder(bob, deep, name)
        pic(bob, deep, "deep.png")
        p = bob.new_page(); s.goto("/?test", page=p); wait(lambda: state(p).get("home"))
        p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: false}))")
        p.evaluate("async (f) => await starsheets.wait(starsheets.run('home:folder', {path: f}))", deep); time.sleep(1.5)
        p.mouse.move(700, 600); p.keyboard.press("Control+a"); time.sleep(0.5)
        click(p, "drive:head:sel:move"); check(wait(lambda: [k for k in targets(p) if k.startswith("drive:move:")], 10), "Drive's Move window is open", sorted(targets(p))[:40])
        shot("18-long-way")
    print(f"{len(FAILS)} FAILED" if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


main()
