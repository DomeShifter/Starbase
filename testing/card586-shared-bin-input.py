#!/usr/bin/env python3
"""Card 586: "Move to bin" in Photos on pictures of others, with real clicks and two people. sam shares a folder bob may change and one he may
only look at; both are in one drive. bob asks, says no, says yes, undoes it (one name is taken by then); the answer to a yes is lost; sam ends
bob's access while the question is open; a drive; the open picture; sam's Bin page says who it was. The server is asked each time what is where.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card586-shared-bin-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (a seed or a control that fails)."""
import json, os, secrets, struct, sys, time, zlib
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


def batch(p): return (state(p).get("home") or {}).get("batch") or {}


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
        def signed_in(n, dark=True):
            c = s.browser.new_context(color_scheme="dark" if dark else "light", viewport={"width": 1200, "height": 800})
            c.add_init_script(_store_js(dark)); _login(c, s.base, who[n], pw[n])
            return c
        sam, bob = signed_in("sam"), signed_in("bob")
        for c in (sam, bob): req(c, "get", "/api/files")
        n = [0]
        def folder(c, parent, name): req(c, "post", f"/api/folders?path={quote(parent, safe='')}&name={quote(name)}"); return f"{parent}/{name}"
        def pic(c, where, name):
            n[0] += 1
            req(c, "post", f"/api/files?folder={quote(where, safe='')}&name={name}&as_is=1", data=png(n[0]))
        lake, look = folder(sam, who["sam"], "Lake"), folder(sam, who["sam"], "Look")
        LAKE, LOOK, GARDEN = [f"lake{i}.png" for i in range(5)], ["look0.png", "look1.png"], [f"garden{i}.png" for i in range(3)]
        for x in LAKE: pic(sam, lake, x)
        for x in LOOK: pic(sam, look, x)
        for c, u in ((sam, "sam"), (bob, "bob")): req(c, "post", f"/api/photos/enable?folder={who[u]}", want=None)
        def share(path, role): post(sam, f"/api/folders/sharing?path={quote(path)}", {"people": {who["bob"]: role}})
        share(lake, "edit"); share(look, "view")
        d = post(sam, "/api/drives", {"name": "Garden club"})
        req(sam, "put", f"/api/drives/{d['id']}/members", headers=J, data=json.dumps({"members": [[who["sam"], "manager"], [who["bob"], "editor"]], "version": d.get("version")}))
        drive = "+" + d["id"]
        for x in GARDEN: pic(sam, drive, x)
        def got(q): return sorted(p["name"] for p in req(bob, "get", f"/api/photos?{q}", want=None).json().get("photos") or [])
        control(wait(lambda: got("shared=with_me") == LAKE + LOOK and got("shared=drives") == GARDEN, 90), "the server lists what is shared", (got("shared=with_me"), got("shared=drives")))
        def inside(path): return sorted(f["name"] for f in req(sam, "get", "/api/files").json()["files"] if f["folder"] == path)
        def ids(path): return {f["name"]: f["id"] for f in req(sam, "get", "/api/files").json()["files"] if f["folder"] == path}
        def binned(c, space=""):
            v = req(c, "get", "/api/bin" + (f"?space={quote(space, safe='')}" if space else "")).json()
            return sorted(x["original"].rsplit("/", 1)[-1] for x in (v if isinstance(v, list) else v.get("items") or v.get("files") or []))
        first = ids(lake)

        def page(c):
            p = c.new_page(); s.goto("/?test", page=p)
            p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
            return p
        p = page(bob)
        sent = []
        p.on("request", lambda r: sent.append(json.loads(r.post_data)) if r.url.endswith("/api/files/batch") and r.method == "POST" else None)
        def begun(op): return [x for x in sent if x["op"] == op]
        def shot(what): p.mouse.move(1190, 420); time.sleep(0.5); s.shot(f"bin-{B}-{what}", page=p)
        control(wait(lambda: targets(p).get("photos:tree:row:h:shared")), "the side menu is there", sorted(targets(p))[:40])
        def everything(row, count):
            click(p, f"photos:tree:row:{row}")
            if (head(p).get("switch") or {}).get("on") is not True: click(p, "photos:head:switch")
            return wait(lambda: len(names(p)) == count, 15)
        def ticked(): return (head(p).get("selection") or {}).get("count")
        def all_ticked(count):
            p.mouse.move(700, 600); p.keyboard.press("Control+a")
            return check(wait(lambda: ticked() == count, 10), f"Ctrl+A ticks {count}", head(p).get("selection"))
        def asked(): return targets(p).get("photos-bin:ok")
        def done(op): return wait(lambda: batch(p).get("op") == op and batch(p).get("state") == "done" and batch(p), 30) or {}

        # 1. Everything shared with bob: five may go, two are only to look at.
        control(everything("h:shared", 7), "Shared with me lists everything", names(p))
        all_ticked(7)
        if not check(wait(lambda: targets(p).get("photos:head:sel:bin"), 5), "Move to bin is offered", head(p).get("selection")):
            print(f"{len(FAILS)} FAILED (the rest needs the button)", flush=True); sys.exit(1)
        shot("1-ticked"); click(p, "photos:head:sel:bin")
        check(wait(asked, 10), "it asks first"); shot("2-question")
        check(not begun("bin") and inside(lake) == LAKE, "nothing went yet", sent)
        p.keyboard.press("Escape")
        check(wait(lambda: not asked(), 5) and not begun("bin") and ticked() == 7 and inside(lake) == LAKE, "Esc: nothing went, the ticks stay", (sent, ticked()))
        click(p, "photos:head:sel:bin"); wait(asked, 10); click(p, "photos-bin:ok")
        b = done("bin")
        check(b.get("moved") == 5 and b.get("undo") == 5, "the bar says five went", b); shot("3-went")
        check((inside(lake), inside(look), binned(sam), binned(bob)) == ([], LOOK, LAKE, []), "all five are in sam's Bin, none in bob's; what he may only look at stays", (inside(lake), inside(look), binned(sam), binned(bob)))
        check(wait(lambda: names(p) == LOOK, 10), "the page shows the two that stay", names(p))

        # 2. One Undo brings all back; a new picture has taken one of the names.
        pic(sam, lake, "lake0.png"); new = ids(lake)["lake0.png"]
        click(p, "job-bar:undo"); b = done("restore"); shot("4-back")
        now = ids(lake)
        check(b and sorted(now) == sorted(LAKE + ["lake0 (2).png"]) and binned(sam) == [], "all five are back", (b, sorted(now), binned(sam)))
        check(now.get("lake0.png") == new and now.get("lake0 (2).png") == first["lake0.png"] and all(now.get(x) == first[x] for x in LAKE[1:]), "the same files, and the new one kept its name", now)
        check(wait(lambda: len(names(p)) == 8, 15), "the page lists them again", names(p))

        # 3. The answer to the yes is lost, and so is the first question whether it ran: it did, and is never sent again.
        jobs = []
        def lose(route):
            if route.request.method == "GET" and len(begun("bin")) > before:
                jobs.append(1)
                if len(jobs) == 1: return route.fulfill(status=500, content_type="application/json", body='{"error": "no word"}')
            elif json.loads(route.request.post_data or "{}").get("op") == "bin": route.fetch(); return route.fulfill(status=502, content_type="application/json", body='{"error": "no word"}')
            route.continue_()
        p.keyboard.press("Escape"); everything("h:shared", 8)
        before = len(begun("bin")); p.route("**/api/files/batch", lose)
        all_ticked(8); click(p, "photos:head:sel:bin"); wait(asked, 10); click(p, "photos-bin:ok"); wait(lambda: "job-bar:undo" in targets(p), 25); shot("5-lost")
        check(len(jobs) >= 2, "the page asked again whether it ran", len(jobs))
        check(len(begun("bin")) == before + 1, "a lost answer: sent once", len(begun("bin")) - before)
        check(len(binned(sam)) == 6 and inside(lake) == [] and inside(look) == LOOK, "exactly those six went", (binned(sam), inside(lake)))
        check("job-bar:undo" in targets(p) and batch(p).get("undo") == 6, "its bar came back, with the Undo", batch(p))
        p.unroute("**/api/files/batch")
        # Meanwhile sam puts one back and deletes it again: that delete isn't bob's to undo.
        def back(name):
            v = req(sam, "get", "/api/bin").json(); x = next(x for x in (v if isinstance(v, list) else v.get("items") or v.get("files")) if x["original"].endswith("/" + name))
            req(sam, "post", f"/api/bin/restore?name={quote(x['name'])}&expect={quote(x['original'])}")
        back("lake1.png"); req(sam, "delete", f"/api/files/{ids(lake)['lake1.png']}", want=(200, 204))
        click(p, "job-bar:undo"); b = done("restore"); shot("5b-later-delete")
        check((len(inside(lake)), binned(sam), b.get("moved"), b.get("refused")) == (5, ["lake1.png"], 5, 1), "that Undo brings five back; what sam deleted himself stays in his Bin", (inside(lake), binned(sam), b))
        back("lake1.png"); check(len(inside(lake)) == 6 and binned(sam) == [], "sam puts that one back", (inside(lake), binned(sam)))
        p.keyboard.press("Escape"); everything("h:shared", 8); all_ticked(8); click(p, "photos:head:sel:bin"); wait(asked, 10); click(p, "photos-bin:ok"); done("bin")

        # 4. sam's Bin page says who it was, and sam brings them back himself.
        q = p; p = sam.new_page(); s.goto("/?test", page=p); wait(lambda: state(p).get("home"))
        p.evaluate("async () => await starsheets.wait(starsheets.run('home:bin', {on: true}))")
        check(wait(lambda: any(k.startswith("bin:restore:") for k in targets(p)), 10), "sam's Bin lists them", sorted(targets(p))[:40]); shot("6-sams-bin")
        for _ in range(6):
            k = next((k for k in targets(p) if k.startswith("bin:restore:")), None)
            if k: click(p, k); time.sleep(0.7)
        check(wait(lambda: len(inside(lake)) == 6, 10) and binned(sam) == [], "sam brings all six back", (inside(lake), binned(sam)))
        p.close(); p = q

        # 5. sam ends bob's Edit while the question is open.
        s.goto("/?test", page=p); p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
        control(everything("h:shared", 8), "all are listed again", names(p))
        all_ticked(8); click(p, "photos:head:sel:bin"); wait(asked, 10); share(lake, "view"); click(p, "photos-bin:ok"); time.sleep(5); shot("7-ended")
        check(len(inside(lake)) == 6 and binned(sam) == [], "nothing went", (inside(lake), binned(sam)))
        check(batch(p).get("undo") == 0 and "job-bar:undo" not in targets(p), "and nothing is offered to undo", batch(p))
        s.goto("/?test", page=p); p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
        everything("h:shared", 8); all_ticked(8)
        off = [x["enabled"] for x in (head(p).get("selection") or {}).get("actions") or [] if x["name"] == "bin"]
        check(off == [False], "only to look at: Move to bin is off", head(p).get("selection"))
        count, t = len(sent), targets(p).get("photos:head:sel:bin")
        if t: p.mouse.click(*t[:2])
        p.keyboard.press("Delete"); time.sleep(1.5)
        check(not asked() and len(sent) == count, "a click on it and the Delete key do nothing", sent[count:])
        p.keyboard.press("Escape")

        # 6. The drive: its own Bin.
        control(everything("h:drives", 3), "the drive's pictures", names(p))
        all_ticked(3); click(p, "photos:head:sel:bin"); check(wait(asked, 10), "a drive asks too"); shot("8-drive-question"); click(p, "photos-bin:ok")
        b = done("bin"); check(b.get("moved") == 3 and inside(drive) == [] and binned(sam, drive) == GARDEN, "they are in the drive's Bin", (b, inside(drive), binned(sam, drive)))
        click(p, "job-bar:undo"); b = done("restore")
        check(inside(drive) == GARDEN and binned(sam, drive) == [], "and back", (b, inside(drive)))

        # 7. The open picture, in light colours.
        c = signed_in("bob", False); r = c.request.post(s.base + "/api/me/settings", headers=J, data=json.dumps({"changes": {"scheme": {"v": "light", "t": int(time.time() * 1000)}}}))
        if r.status != 200: invalid(f"the colours can't be chosen: {r.status}")
        p = page(c); wait(lambda: targets(p).get("photos:tree:row:h:drives")); control(everything("h:drives", 3), "the drive again", names(p))
        t = wait(lambda: targets(p).get("photos:tile:0"), 10); control(t, "a picture to click")
        p.mouse.click(*t[:2]); check(wait(lambda: photos(p).get("viewer"), 10), "the picture opens")
        p.mouse.move(600, 300); p.mouse.move(640, 320)
        click(p, "viewer:bin"); check(wait(asked, 10), "the open picture asks too"); shot("9-viewer-question"); click(p, "photos-bin:ok")
        done("bin"); check(len(inside(drive)) == 2 and len(binned(sam, drive)) == 1, "that one went", (inside(drive), binned(sam, drive))); shot("10-viewer-went")
        click(p, "job-bar:undo"); done("restore"); check(inside(drive) == GARDEN, "and came back", inside(drive))
    print(f"{len(FAILS)} FAILED" if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


main()
