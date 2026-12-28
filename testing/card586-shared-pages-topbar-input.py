#!/usr/bin/env python3
"""Card 586: Photos' "Shared with me" and "Shared drives" have My files' top bar, with real clicks.
sam shares with bob: a folder (one picture of it locked, one in a folder inside), one single picture, and an album holding a picture of a
folder bob can't open; both are in one drive, and sam alone in another. bob sees the overview, switches Include subfolders on and sees each
picture once; the bar stands where My files' bar stands; Type, order, slideshow, selecting and Download work; the album's picture is not
downloaded; nothing gets into bob's All photos; when sam takes the folder back, its pictures go.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card586-shared-pages-topbar-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (a seed or a control that fails)."""
import json, os, secrets, struct, sys, time, zipfile, zlib
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []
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


def png(n):
    """A made-up landscape: sky, a sun and two hills."""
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
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"tEXt", f"n\0{n}-{secrets.token_hex(4)}".encode()) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b"")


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
        def signed_in(n, dark=False, size=(1280, 860)):
            c = s.browser.new_context(color_scheme="dark" if dark else "light", viewport={"width": size[0], "height": size[1]}, accept_downloads=True)
            c.add_init_script(_store_js(dark)); _login(c, s.base, who[n], pw[n])
            return c
        sam, bob = signed_in("sam"), signed_in("bob")
        for c in (sam, bob): req(c, "get", "/api/files")
        n = [0]
        def folder(c, parent, name): req(c, "post", f"/api/folders?path={quote(parent, safe='')}&name={quote(name)}"); return f"{parent}/{name}"
        def pic(c, where, name):
            n[0] += 1
            req(c, "post", f"/api/files?folder={quote(where, safe='')}&name={name}&as_is=1", data=png(n[0]))
        holiday = folder(sam, who["sam"], "Holiday"); day2 = folder(sam, holiday, "Day 2"); private = folder(sam, who["sam"], "ZZPRIVATE")
        for i in range(5): pic(sam, holiday, f"holiday{i}.png")
        pic(sam, day2, "day2.png"); pic(sam, holiday, "zzlocked.png")
        for x in ("party.png", "zzunshared.png", "single.png"): pic(sam, private, x)
        mine = folder(bob, who["bob"], "Garden")
        for i in range(4): pic(bob, who["bob"], f"own{i}.png")
        pic(bob, mine, "own9.png")
        for c, u in ((sam, "sam"), (bob, "bob")): req(c, "post", f"/api/photos/enable?folder={who[u]}", want=None)
        def ids(): return {p["name"]: p["id"] for p in req(sam, "get", "/api/photos?all=1", want=None).json().get("photos") or []}
        all_sams = ("party.png", "single.png", "zzlocked.png", "zzunshared.png", "day2.png")
        control(wait(lambda: all(x in ids() for x in all_sams)), "sam's pictures are read", ids())
        file = ids()
        post(sam, f"/api/folders/sharing?path={quote(holiday)}", {"people": {who["bob"]: "view"}})
        r = req(sam, "post", f"/api/files/{file['single.png']}/sharing", want=None, headers=J, data=json.dumps({"people": {who["bob"]: "view"}}))
        control(r.status == 200, "the single picture is shared", (r.status, r.text()[:200]))
        album = post(sam, "/api/photos/albums", {"name": "Party", "files": [file["party.png"]]})["id"]
        post(sam, f"/api/photos/albums/{who['sam']}/{album}/members", {"members": [[who["bob"], "viewer"]]})
        post(sam, "/api/photos/locked/add", {"files": [file["zzlocked.png"]]})
        for name, members in (("Garden club", [[who["sam"], "manager"], [who["bob"], "viewer"]]), ("ZZOTHER", [[who["sam"], "manager"]])):
            d = post(sam, "/api/drives", {"name": name})
            if len(members) > 1:
                req(sam, "put", f"/api/drives/{d['id']}/members", headers=J, data=json.dumps({"members": members, "version": d.get("version")}))
            for i in range(3): pic(sam, "+" + d["id"], f"{'zzother' if name == 'ZZOTHER' else 'garden'}{i}.png")

        want = sorted([f"holiday{i}.png" for i in range(5)] + ["day2.png", "single.png", "party.png"])
        garden = [f"garden{i}.png" for i in range(3)]
        for q, w in (("with_me", want), ("drives", garden)):
            def got(): return req(bob, "get", f"/api/photos?shared={q}", want=None)
            ok = wait(lambda: sorted(p["name"] for p in got().json()["photos"]) == w and not got().json()["waiting"])
            check(ok and "ZZ" not in got().text() and "zz" not in got().text(), f"the server lists {q}: each once, nothing private", got().text()[:300])

        def page(c):
            p = c.new_page(); s.goto("/?test", page=p)
            p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
            return p
        p = page(bob)
        asked = []
        p.on("request", lambda r: asked.append((r.method, r.url)))
        control(wait(lambda: targets(p).get("photos:tree:row:h:shared")), "the side menu is there", sorted(targets(p))[:40])

        def bar(p): t = targets(p); return {k: [round(v) for v in t[f"photos:head:{k}"][:2]] for k in ("switch", "slideshow", "sort", "type", "back") if f"photos:head:{k}" in t}
        # A folder has its share chip before the switch; everything else stands where it stands there.
        def same(a, b): return {k: v[1] for k, v in a.items()} == {k: v[1] for k, v in b.items()} and all(a.get(k) == b.get(k) for k in ("sort", "type", "back"))
        click(p, f"photos:tree:row:{who['bob']}")
        wait(lambda: head(p).get("title") == "My files")
        files_bar = bar(p)
        control(len(files_bar) == 5, "My files has its bar", files_bar)

        # Shared with me: the overview, then everything.
        click(p, "photos:tree:row:h:shared")
        check(wait(lambda: head(p).get("title") == "Shared with me" and names(p) == ["single.png"]), "the overview shows the single picture", (head(p).get("title"), names(p)))
        check(wait(lambda: shared(p).get("folders") == ["Holiday"] and shared(p).get("albums") == ["Party"]), "and the folder and the album", shared(p))
        here = bar(p)
        check(same(here, files_bar), "the bar stands where My files' bar stands", (here, files_bar))
        if not click(p, "photos:head:switch"):
            print(f"{len(FAILS)} FAILED (the rest needs the switch)", flush=True); sys.exit(1)
        check(wait(lambda: names(p) == want), "Include subfolders: every shared picture once", names(p))
        check(shared(p).get("look_only") == ["party.png"], "the album's picture is to look at only", shared(p).get("look_only"))
        check(bar(p) == here, "the bar has not moved", (bar(p), here))
        p.mouse.move(800, 500); p.mouse.wheel(0, 300); time.sleep(0.4); p.mouse.wheel(0, -600)
        click(p, "photos:head:sort"); p.keyboard.press("Escape"); time.sleep(0.4)
        check(head(p).get("title") == "Shared with me" and names(p) == want, "the order's menu opens and closes, the page stays", names(p))
        if click(p, "photo-search"):
            p.keyboard.type("party", delay=40)
            check(wait(lambda: names(p) == ["party.png"], 10), "the search searches this page", names(p))
            p.keyboard.press("Control+a"); p.keyboard.press("Delete")
            check(wait(lambda: names(p) == want, 10), "the search emptied, all are back", names(p))
            p.keyboard.press("Escape"); time.sleep(0.4)
        click(p, "photos:head:slideshow")
        check(wait(lambda: photos(p).get("viewer")), "the slideshow plays", photos(p).get("viewer"))
        p.keyboard.press("Escape"); wait(lambda: not photos(p).get("viewer"), 10)

        # Selecting: Download alone, without the album's picture.
        p.mouse.move(800, 700); click(p, "photos:tile:0"); wait(lambda: photos(p).get("viewer"), 10); p.keyboard.press("Escape"); wait(lambda: not photos(p).get("viewer"), 10)
        p.keyboard.press("Control+a")
        sel = wait(lambda: head(p).get("selection"), 10) or {}
        check(sel.get("count") == len(want) and [a["name"] for a in sel.get("actions") or []] == ["copy-to-mine", "download"], "Ctrl+A ticks them all; Copy to my files and Download are all that is offered", sel)
        s.shot(f"586-{B}-selected-1280", page=p)
        before = len(asked)
        p.keyboard.press("Delete"); time.sleep(1)
        check(names(p) == want and not [a for a in asked[before:] if a[0] in ("DELETE", "PUT")], "Delete does nothing here", asked[before:][-4:])
        try:
            with p.expect_download(timeout=30000) as d: click(p, "photos:head:sel:download")
            inside = sorted(os.path.basename(x) for x in zipfile.ZipFile(d.value.path()).namelist())
        except Exception as e: inside = f"{e} {[a[:2] for a in asked if 'zip' in a[1]]}"
        check(inside == [x for x in want if x != "party.png"], "the zip that arrives holds the others, not the album's picture", inside)
        p.keyboard.press("Escape"); wait(lambda: not head(p).get("selection"), 10)

        # Shared drives: its own switch, off at first.
        click(p, "photos:tree:row:h:drives")
        check(wait(lambda: head(p).get("title") == "Shared drives" and shared(p).get("drives") == ["Garden club"]), "Shared drives shows bob's drive, not the other", (head(p).get("title"), shared(p).get("drives")))
        check((head(p).get("switch") or {}).get("on") is False and bar(p) == here, "its own switch is off; the same bar", (head(p).get("switch"), bar(p), here))
        click(p, "photos:head:switch")
        check(wait(lambda: names(p) == garden), "on: the drive's pictures", names(p))
        click(p, "photos:head:back")
        check(wait(lambda: head(p).get("title") == "Shared with me" and names(p) == want), "back: Shared with me, still all", names(p))
        everything = req(bob, "get", "/api/photos?all=1").text()
        check("own0.png" in everything and not [x for x in want + garden if x in everything], "nothing shared is in All photos", everything[:200])

        # The page remembers; what sam takes back goes.
        s.goto("/?test", page=p)
        p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
        click(p, "photos:tree:row:h:shared")
        check(wait(lambda: names(p) == want), "after a reload Include subfolders is still on", names(p))
        shots(s, signed_in, who, want)
        post(sam, f"/api/folders/sharing?path={quote(holiday)}", {"people": {who["bob"]: "remove"}})
        # No message is sent when sharing changes: the page is read again when it is opened.
        click(p, f"photos:tree:row:{who['bob']}"); click(p, "photos:tree:row:h:shared")
        check(wait(lambda: names(p) == ["party.png", "single.png"], 30), "the folder taken back: gone when the page is opened again", names(p))
        img = req(bob, "get", f"/api/photos/thumb/{file['holiday0.png']}/256", want=None)
        check(img.status in (403, 404), "and their address gives nothing", img.status)
    print(f"{len(FAILS)} FAILED" if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


def shots(s, signed_in, who, want):
    """The pages beside My files, at two widths, light and dark (Photos is always dark, so both must look the same): to be looked at."""
    for dark in (False, True):
        for size in ((1280, 860), (640, 860)):
            c = signed_in("bob", dark, size)
            r = c.request.post(s.base + "/api/me/settings", headers=J, data=json.dumps({"changes": {"scheme": {"v": "dark" if dark else "light", "t": int(time.time() * 1000)}}}))
            if r.status != 200: invalid(f"the colours can't be chosen: {r.status}")
            p = c.new_page(); s.goto("/?test", page=p)
            p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
            wait(lambda: head(p).get("title"))
            def show(row, title):
                name = f"photos:tree:row:{row}"
                if not wait(lambda: targets(p).get(name), 3):
                    for t in ("photos:menu",):
                        if targets(p).get(t): click(p, t); break
                if targets(p).get(name): click(p, name)
                ok = wait(lambda: head(p).get("title") == title, 10)
                if not ok: print("NOTE no shot of", title, size, sorted(k for k in targets(p) if "menu" in k)[:20], flush=True)
                return ok
            tag = f"{size[0]}-{'dark' if dark else 'light'}"
            def switch(on):
                if (head(p).get("switch") or {}).get("on") is not on: click(p, "photos:head:switch")
            def snap(n):
                time.sleep(2.5)
                for _ in range(5):
                    t = next((k for k in targets(p) if "dismiss" in k.lower()), None)
                    if not t: break
                    click(p, t)
                f = os.path.join(s.shots, f"586-{B}-{n}-{tag}.png")
                p.mouse.move(size[0] - 5, 850); time.sleep(0.4); p.screenshot(path=f); print("shot", f, flush=True)
            if show(who["bob"], "My files"): snap("1-myfiles")
            if show("h:shared", "Shared with me"):
                switch(True); wait(lambda: names(p) == want, 15); snap("3-shared-all"); switch(False); wait(lambda: names(p) == ["single.png"], 15); snap("2-shared-overview"); switch(True)
            if show("h:drives", "Shared drives"):
                switch(False); snap("4-drives"); switch(True); wait(lambda: len(names(p)) == 3, 15); snap("5-drives-all")
            c.close()


main()
