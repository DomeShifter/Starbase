#!/usr/bin/env python3
"""Card 585: a shared drive opened in Photos by its members, with real clicks on the side menu.
ada owns the server and is in no drive but the last one. Four drives, so each member is the first to open one: bob (Manager, looks for
pictures only in a folder of his), dora (Editor, never chose folders), cem (Viewer), ada (the server's owner AND a Manager of her drive,
pictures only from a folder of hers: the case that was reported). Each sees the pictures without reloading, opens a
folder inside and a picture big; the drive's pictures are not in All photos; ada gets nothing on bob's addresses; cem is taken
out while the drive is open and loses it.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card585-drive-in-photos-input.py
Exit 1 on any FAIL, 3 when the test itself is broken (a seed or a control that fails)."""
import json, os, random, secrets, struct, sys, time, zlib
from urllib.parse import quote
from starbase_browser import session, _store_js, _login, J

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
B = os.environ.get("SBK_BROWSER") or "chromium"
FAILS = []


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


def field(p, key):
    """A value of the open Photos page, wherever the test state keeps it."""
    def find(v):
        if isinstance(v, dict):
            if key in v and "enabled" in v: return (v[key],)
            for x in v.values():
                r = find(x)
                if r: return r
        return None
    r = find((state(p).get("home") or {}).get("photos"))
    if r is None: invalid(f"the test state has no Photos field {key}")
    return r[0]


def click(p, name, double=False):
    t = wait(lambda: targets(p).get(name))
    if not check(t, f"{name} is on the page", sorted(k for k in targets(p) if k.startswith("photos:"))[:40]): return False
    x, y = t[:2]
    p.mouse.move(x, y); time.sleep(0.2)
    (p.mouse.dblclick if double else p.mouse.click)(x, y)
    time.sleep(0.6)
    return True


def png(seed):
    w = h = 160; r = random.Random(seed); c = [r.randrange(60, 250) for _ in range(3)]
    raw = b"".join(b"\0" + b"".join(bytes([(x + c[0]) % 256, (y + c[1]) % 256, c[2]]) for x in range(w)) for y in range(h))
    def ch(t, d): return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b"")


def main():
    with session(browser=B, verify_theme=False) as s:
        ada = s.owner_ctx()
        run = secrets.token_hex(3)
        def req(ctx, m, path, want=(200, 201), **kw):
            r = getattr(ctx.request, m)(s.base + path, **kw)
            if want and r.status not in want: invalid(f"seed {m} {path}: {r.status} {r.text()[:200]}")
            return r
        who, ctx = {}, {}
        for n in ("bob", "dora", "cem"):
            u, pw = f"{n}{run}", "sbk-" + secrets.token_hex(6)
            req(ada, "post", "/api/users", headers=J, data=json.dumps({"username": u, "name": n.title(), "password": pw}))
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
            c.add_init_script(_store_js(False)); _login(c, s.base, u, pw)
            req(c, "get", "/api/files"); who[n], ctx[n] = u, c
        bob = ctx["bob"]
        req(bob, "post", f"/api/folders?path={who['bob']}&name=Pics")
        req(bob, "post", f"/api/files?folder={who['bob']}/Pics&name=own.png&as_is=1", data=png(1))
        req(bob, "post", "/api/library-paths/photos-mode", headers=J, data=json.dumps({"mode": "only"}))
        req(bob, "post", "/api/library-paths/photos-only", headers=J, data=json.dumps({"path": f"{who['bob']}/Pics"}))
        c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900}); c.add_init_script(_store_js(False)); _login(c, s.base, "ada", "adapassword")
        who["ada"], ctx["ada"], pics = "ada", c, f"Pics{run}"
        req(c, "post", f"/api/folders?path=ada&name={pics}")
        req(c, "post", f"/api/files?folder=ada/{pics}&name=own.png&as_is=1", data=png(999))
        req(c, "post", "/api/library-paths/photos-mode", headers=J, data=json.dumps({"mode": "only"}))
        req(c, "post", "/api/library-paths/photos-only", headers=J, data=json.dumps({"path": f"ada/{pics}"}))
        drives = {}
        for k, n in enumerate(("bob", "dora", "cem", "ada")):
            d = req(bob, "post", "/api/drives", headers=J, data=json.dumps({"name": f"Team {n} {run}"})).json()
            top = "+" + d["id"]
            req(bob, "put", f"/api/drives/{d['id']}/members", headers=J, data=json.dumps(
                {"members": [[who["bob"], "manager"], [who["dora"], "editor"], [who["cem"], "viewer"]] + ([["ada", "manager"]] if n == "ada" else []), "version": d.get("version")}))
            req(bob, "post", f"/api/folders?path={quote(top, safe='')}&name=Trip")
            for i in range(12):
                f = top + ("/Trip" if i % 3 == 0 else "")
                req(bob, "post", f"/api/files?folder={quote(f, safe='')}&name=drive{k}-{i:02}.png&as_is=1", data=png(100 * k + i + 2))
            drives[n] = d["id"]

        for n in ("bob", "dora", "cem", "ada"):
            top, p = "+" + drives[n], ctx[n].new_page()
            asked = []
            p.on("request", lambda r: asked.append(r.url) if "api/photos?folder=" in r.url else None)
            s.goto("/?test", page=p)
            p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
            wait(lambda: any(k.startswith("photos:tree:") for k in targets(p)))
            row = f"photos:tree:row:d:{top}"
            if not wait(lambda: targets(p).get(row), 6): click(p, "photos:tree:toggle:h:drives")
            control(wait(lambda: targets(p).get(row)), f"{n}: the drive's row is in the side menu", sorted(targets(p))[:60])
            click(p, row)
            ok = wait(lambda: field(p, "folder") == top and field(p, "count") >= 1)
            check(ok, f"{n}: the drive opens and its pictures come without reloading",
                  {k: field(p, k) for k in ("folder", "count", "enabled", "error", "waiting")} | {"asked": asked[-3:]})
            check(wait(lambda: field(p, "count") == 12), f"{n}: all 12, the ones in Trip too", field(p, "count"))
            check(not field(p, "error") and field(p, "enabled") is True, f"{n}: no red line and no question to turn Photos on", (field(p, "error"), field(p, "enabled")))
            time.sleep(1.5); s.shot(f"585-{B}-{n}-drive", page=p)
            if n == "bob":
                p.mouse.move(800, 500); p.mouse.wheel(0, 300); time.sleep(0.5)
                p.mouse.wheel(0, -600); time.sleep(0.5)
                check(field(p, "folder") == top and field(p, "count") == 12, "bob: scrolling the pictures changes nothing", field(p, "folder"))
                if click(p, "photo-search"):
                    p.keyboard.type("drive0-01", delay=40)
                    check(wait(lambda: field(p, "query") == "drive0-01", 10), "bob: typing in the search box arrives", field(p, "query"))
                    p.keyboard.press("Control+a"); p.keyboard.press("Delete")
                    check(wait(lambda: not field(p, "query") and field(p, "folder") == top and field(p, "count") == 12, 10), "bob: the search emptied, the drive is still open", (field(p, "query"), field(p, "folder")))
            if click(p, "photos:tile:0", double=True):
                check(wait(lambda: field(p, "viewer")), f"{n}: a picture opens big", field(p, "viewer"))
                check(wait(lambda: field(p, "viewer")["showing"] not in ("none", "256")), f"{n}: the big picture arrived", (field(p, "viewer") or {}).get("showing"))
                p.keyboard.press("Escape"); wait(lambda: not field(p, "viewer"), 10)
            sub = f"photos:tree:row:d:{top}/Trip"
            if not wait(lambda: targets(p).get(sub), 3): click(p, f"photos:tree:toggle:d:{top}")
            if click(p, sub):
                check(wait(lambda: field(p, "folder") == f"{top}/Trip" and field(p, "count") == 4), f"{n}: the folder inside shows its 4", (field(p, "folder"), field(p, "count")))
            everything = req(ctx[n], "get", "/api/photos?all=1").text()
            check("drive" not in everything, f"{n}: none of them in All photos", everything[:200])
            if n == "bob": control("own.png" in (wait(lambda: (lambda t: t if "own.png" in t else None)(req(bob, "get", "/api/photos?all=1").text())) or ""), "bob's own picture is in All photos")

        # ada, the server's owner, is not in bob's drive: his addresses: the list, a picture, and the page itself.
        top = "+" + drives["bob"]
        url = f"/api/photos?folder={quote(top, safe='')}&sub=1"
        r = req(bob, "get", url, want=None)  # before card 585: 403, the red line
        seen = r.json().get("photos") or []
        if not check(r.status == 200 and len(seen) == 12, "the drive's address gives bob its 12 pictures", (r.status, r.text()[:200])):
            print(f"{len(FAILS)} FAILED (the rest needs what bob may see)", flush=True); sys.exit(1)
        r = req(ada, "get", url, want=None); fake = req(ada, "get", "/api/photos?folder=%2Babcdef012345&sub=1", want=None)
        check(r.status == 403 and r.text() == fake.text() and "drive0" not in r.text(), "ada gets nothing on the drive's address, as for a made-up one", (r.status, r.text()[:200]))
        pic = f"/api/photos/thumb/{seen[0]['id']}/1024?v={seen[0]['v']}"
        control(wait(lambda: req(bob, "get", pic, want=None).status == 200), "the picture's address gives bob the picture")
        check(req(ada, "get", pic, want=None).status == 404, "ada gets nothing on a picture's address")
        c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900}); c.add_init_script(_store_js(False)); _login(c, s.base, "ada", "adapassword")
        a = c.new_page(); s.goto("/?test", page=a)
        a.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))"); time.sleep(4)
        check(not [k for k in targets(a) if any(d in k for m, d in drives.items() if m != "ada") and ":d:" in k], "ada's side menu has no row of the drives she is not in", [k for k in targets(a) if ":d:" in k])

        # cem is taken out while the drive is open.
        p, top = ctx["cem"].pages[0], "+" + drives["cem"]
        click(p, f"photos:tree:row:d:{top}")
        control(wait(lambda: field(p, "folder") == top and field(p, "count") == 12), "cem has the drive open", field(p, "folder"))
        v = req(bob, "get", f"/api/drives/{drives['cem']}").json()["version"]
        req(bob, "put", f"/api/drives/{drives['cem']}/members", headers=J, data=json.dumps({"members": [[who["bob"], "manager"], [who["dora"], "editor"]], "version": v}))
        gone = req(ctx["cem"], "get", f"/api/photos?folder={quote(top, safe='')}&sub=1", want=None)
        check(gone.status == 403 and "drive2" not in gone.text(), "cem, taken out, gets nothing more from the server", gone.status)
        s.goto("/?test", page=p)
        p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))"); time.sleep(4)
        check(not targets(p).get(f"photos:tree:row:d:{top}") and field(p, "folder") != top, "cem's page has no such drive any more", field(p, "folder"))
    print(f"{len(FAILS)} FAILED" if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


main()
