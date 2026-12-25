#!/usr/bin/env python3
"""Cards 548 and 585b, with real clicks: "Just show my photos." ada owns the server, bob has an account and pictures of his own.
1. ada's All photos shows only her own pictures while bob has some; bob's open under Everyone's files, Include subfolders too.
2. A shared drive with a folder inside: its row shows its number, the open drive is the highlighted row, Include subfolders turns
   off and on (8 pictures, 12 with the folder). Somebody who can only view it is offered no Move to bin, and Delete does nothing.
3. In All photos Ctrl+A counts only ada's own, and Delete then leaves every picture of bob's where it was.
Run: TESTN=<n> SBK_SKIP_UP=1 SBK_BROWSER=chromium|firefox starbase-browser-kit run JOB testing/card548-just-my-photos-input.py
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


def head(p): return field(p, "head") or {}
def tree(p): return field(p, "tree")["tree"]


def open_photos(s, c):
    p = c.new_page(); s.goto("/?test", page=p)
    p.evaluate("async () => await starsheets.wait(starsheets.run('home:photos', {on: true}))")
    control(wait(lambda: any(k.startswith("photos:tree:") for k in targets(p))), "Photos is open")
    return p


def open_row(p, row, heading):
    if not wait(lambda: targets(p).get(f"photos:tree:row:{row}"), 6): click(p, f"photos:tree:toggle:{heading}")
    control(wait(lambda: targets(p).get(f"photos:tree:row:{row}")), f"the row is in the side menu ({row.split(':')[0]}:)", sorted(targets(p))[:60])
    click(p, f"photos:tree:row:{row}")


def main():
    with session(browser=B, verify_theme=False) as s:
        admin = s.owner_ctx()
        run = secrets.token_hex(3)
        def req(ctx, m, path, want=(200, 201), **kw):
            r = getattr(ctx.request, m)(s.base + path, **kw)
            if want and r.status not in want: invalid(f"seed {m} {path}: {r.status} {r.text()[:200]}")
            return r
        def person(u, pw):
            c = s.browser.new_context(color_scheme="light", viewport={"width": 1300, "height": 900})
            c.add_init_script(_store_js(False)); _login(c, s.base, u, pw); req(c, "get", "/api/files")
            return c
        bob, pw = f"bob{run}", "sbk-" + secrets.token_hex(6)
        req(admin, "post", "/api/users", headers=J, data=json.dumps({"username": bob, "name": "Bob", "password": pw}))
        ada, bobs = person("ada", "adapassword"), person(bob, pw)
        def picture(c, folder, name, seed): req(c, "post", f"/api/files?folder={quote(folder, safe='')}&name={name}&as_is=1", data=png(seed))
        seed = random.randrange(10**6) * 100
        req(ada, "post", f"/api/folders?path=ada&name=Mine{run}")
        for i in range(4): picture(ada, f"ada/Mine{run}", f"mine{run}-{i}.png", seed + i)
        for f in ("Pics", "Pics/Deep"): req(bobs, "post", f"/api/folders?path={quote(bob + '/' + f.rpartition('/')[0], safe='').rstrip('/') if '/' in f else bob}&name={f.rpartition('/')[2]}")
        for i in range(6): picture(bobs, f"{bob}/Pics" + ("/Deep" if i < 2 else ""), f"theirs{run}-{i}.png", seed + 10 + i)
        for c, u in ((ada, "ada"), (bobs, bob)): req(c, "post", f"/api/photos/enable?folder={u}")
        def listed(c, more="all=1"): return [x["name"] for x in req(c, "get", f"/api/photos?{more}").json()["photos"]]
        control(wait(lambda: sum(n.startswith("theirs") for n in listed(bobs)) == 6), "bob's six pictures are in his own All photos")
        control(wait(lambda: sum(n.startswith("mine" + run) for n in listed(ada)) == 4), "ada's four are in hers")
        d = req(ada, "post", "/api/drives", headers=J, data=json.dumps({"name": f"Team {run}"})).json()
        top = "+" + d["id"]
        req(ada, "put", f"/api/drives/{d['id']}/members", headers=J, data=json.dumps({"members": [["ada", "manager"], [bob, "viewer"]], "version": d.get("version")}))
        req(ada, "post", f"/api/folders?path={quote(top, safe='')}&name=Trip")
        for i in range(12): picture(ada, top + ("/Trip" if i % 3 == 0 else ""), f"drive{run}-{i:02}.png", seed + 30 + i)

        # 1. ada's All photos.
        p = open_photos(s, ada)
        control(wait(lambda: head(p).get("page") is True and field(p, "count") >= 4), "All photos is open with pictures", head(p))
        time.sleep(3)
        names = listed(ada)
        others = [n for n in names if n.startswith(("theirs", "drive"))]
        check(not others, "ada's All photos holds nobody else's pictures", others)
        shown = field(p, "searchHits")
        check(shown and not [n for n in shown if n.startswith(("theirs", "drive"))], "the page shows none of them", shown)
        check(field(p, "count") == len(names) - len(others), "the page counts ada's own only", (field(p, "count"), len(names), len(others)))
        s.shot(f"548-{B}-all-photos", page=p)
        open_row(p, f"e:{bob}/Pics" if targets(p).get(f"photos:tree:row:e:{bob}/Pics") else f"e:{bob}", "e:")
        check(wait(lambda: field(p, "count") == 6), "bob's six open under Everyone's files, the folder inside too", (field(p, "folder"), field(p, "count"), field(p, "error")))
        check((head(p).get("switch") or {}).get("enabled") is True, "Include subfolders can be used there", head(p).get("switch"))
        check(tree(p)["selected"] in (f"e:{bob}", f"e:{bob}/Pics"), "bob's row is the highlighted one", tree(p)["selected"])

        # 2. The drive.
        control(wait(lambda: len(listed(ada, f"folder={quote(top, safe='')}&sub=1")) == 12), "the drive has twelve pictures")
        p.close(); p = open_photos(s, ada)
        open_row(p, f"d:{top}", "h:drives")
        control(wait(lambda: field(p, "folder") == top and field(p, "count") == 12), "the drive is open", (field(p, "folder"), field(p, "count")))
        check(wait(lambda: tree(p)["counts"].get(f"d:{top}") == 12, 20), "the drive's row shows 12", tree(p)["counts"])
        check(tree(p)["selected"] == f"d:{top}", "the drive is the highlighted row", tree(p)["selected"])
        check("12 pictures" in str(head(p).get("count")), "the line above the pictures says 12", head(p).get("count"))
        sw = head(p).get("switch") or {}
        check(sw.get("enabled") and sw.get("on"), "Include subfolders is on and can be used", sw)
        s.shot(f"548-{B}-drive", page=p)
        if click(p, "photos:head:switch"):
            check(wait(lambda: field(p, "count") == 8, 15), "switched off: the drive's own 8", field(p, "count"))
            click(p, "photos:head:switch")
            check(wait(lambda: field(p, "count") == 12, 15), "switched on again: 12", field(p, "count"))
        p.close()
        p = open_photos(s, bobs)
        open_row(p, f"d:{top}", "h:drives")
        control(wait(lambda: field(p, "folder") == top and field(p, "count") == 12), "bob, who can only view, has the drive open", field(p, "count"))
        p.keyboard.press("Control+a")
        sel = wait(lambda: head(p).get("selection"), 10) or {}
        control(sel.get("count") == 12, "bob selected all twelve", sel)
        on = {a["name"]: a["enabled"] for a in sel["actions"]}
        check(sum(bool(v) for v in on.values()) == 1, "bob is offered Download only", on)
        p.keyboard.press("Delete"); time.sleep(2)
        check(field(p, "count") == 12, "Delete does nothing for bob", field(p, "count"))
        p.close()

        # 3. Select all and Delete in All photos.
        where = lambda: sorted((f["name"], f["folder"]) for f in req(bobs, "get", "/api/files").json()["files"] if f["name"].startswith("theirs"))
        before = where(); control(len(before) == 6, "bob's six files", before)
        p = open_photos(s, ada)
        control(wait(lambda: head(p).get("page") is True and field(p, "count") >= 4), "All photos is open again")
        time.sleep(3); own = [n for n in listed(ada) if not n.startswith(("theirs", "drive"))]
        p.mouse.move(800, 500); p.keyboard.press("Control+a")
        sel = wait(lambda: head(p).get("selection"), 10) or {}
        check(sel.get("count") == len(own), "Ctrl+A in All photos counts ada's own only", (sel.get("count"), len(own)))
        s.shot(f"548-{B}-select-all", page=p)
        p.keyboard.press("Delete")
        check(wait(lambda: not [n for n in listed(ada) if n.startswith("mine" + run)], 30), "ada's own went to the Bin")
        check(where() == before, "every picture of bob's is where it was", where())
        p.close()
    print(f"{len(FAILS)} FAILED" if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)


main()
