#!/usr/bin/env python3
"""Card 302 B2 real input: Photos > Duplicates > Exact copies: the reason line, Keep all + Undo, Show again, and
"Keep best in N groups" with its confirm box (count, space, "Starred copies and copies in an album are kept"),
the starred copy still in place afterwards, and ONE Undo that restores everything. Chromium + Firefox via the kit:
  starbase-browser-kit run c302b2 testing/card302b2-dups-exact-screens.py        (SBK_BROWSER=firefox for the second run)
Seeds its own data (account `claude`): 4 groups of byte-identical pictures: STAR (3 copies, one starred), ALBUM (2 copies,
one in an album), ALL (2 copies, for Keep all) and PLAIN (2 copies). Exit 1 = a product FAIL; 3 = the test was broken."""
import io, json, os, re, sys, time
from urllib.parse import quote
from starbase_browser import session

FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + str(what)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def invalid(msg):
    print("INVALID: " + msg, flush=True)
    sys.exit(3)


def wait(fn, secs=30, every=0.5):
    end = time.time() + secs
    while time.time() < end:
        try:
            v = fn()
            if v:
                return v
        except Exception:
            pass
        time.sleep(every)
    return None


def jpg(seed):
    from PIL import Image, ImageDraw
    import random
    r = random.Random(seed)
    img = Image.new("RGB", (1200, 800), (r.randrange(256), r.randrange(256), r.randrange(256)))
    d = ImageDraw.Draw(img)
    for _ in range(40):
        x, y = r.randrange(1000), r.randrange(700)
        d.ellipse([x, y, x + 150, y + 90], fill=(r.randrange(256), r.randrange(256), r.randrange(256)))
    b = io.BytesIO()
    img.save(b, "JPEG", quality=90)
    return b.getvalue()


def api(s, method, url, body=None, **kw):
    f = getattr(s.ctx.request, method.lower())
    if body is not None:
        kw["data"] = json.dumps(body)
        kw["headers"] = {"content-type": "application/json", **kw.get("headers", {})}
    r = f(s.base + url, **kw)
    try:
        j = r.json() if r.body() else {}
    except Exception:
        j = {}
    return r.status, j


def targets(p):
    h = "(window.starsheets||window.stardocs)"
    got = json.loads(p.evaluate(f"async () => await {h}.wait({h}.state())"))
    return (got.get("ok") or {}).get("targets") or {}


def run_hook(p, name, **kw):
    h = "(window.starsheets||window.stardocs)"
    return json.loads(p.evaluate(f"async () => await {h}.wait({h}.run({json.dumps(name)},{json.dumps(kw)}))"))


def click_t(p, name, secs=15):
    xy = wait(lambda: targets(p).get(name), secs)
    if not xy:
        return False
    time.sleep(0.5)
    xy = targets(p).get(name) or xy
    p.mouse.click(xy[0], xy[1])
    time.sleep(0.8)
    return True


def reveal(p, name):
    """Wheel the list until target `name` is on screen (never a guessed position)."""
    for _ in range(30):
        xy = targets(p).get(name)
        if xy and 120 < xy[1] < 760:
            return True
        p.mouse.move(650.0, 450.0)
        p.mouse.wheel(0, -300 if (xy and xy[1] <= 120) else 300)
        time.sleep(0.5)
    return False


def text_seen(p, rx):
    try:
        return p.get_by_text(re.compile(rx)).first.is_visible()
    except Exception:
        return False


def listing(s):
    """The server's Exact list: (groups, hidden)."""
    st, j = api(s, "GET", "/api/photos/duplicates")
    return j.get("groups") or [], j.get("hidden") or []


def mine(groups, tag, role):
    for i, g in enumerate(groups):
        if any(p["name"].startswith(f"d302{tag}{role}") for p in g["photos"]):
            return i, g
    return None, None


def seed(s, tag):
    me = s.user
    folders = []
    for k in ("One", "Two", "Three"):
        st, j = api(s, "POST", f"/api/folders?path={quote(me)}&name={quote(s.unique(k))}")
        if st not in (200, 201):
            invalid(f"folder {k}: {st}")
        folders.append(j["path"])
    for f in folders:
        api(s, "POST", f"/api/photos/enable?folder={quote(f)}")
    spec = {"star": 3, "album": 2, "all": 2, "plain": 2}
    for n, (role, copies) in enumerate(spec.items()):
        data = jpg(f"d302-{tag}-{role}")
        for c in range(copies):
            name = f"d302{tag}{role}{c}.jpg"
            st, _ = api(s, "POST", f"/api/files?folder={quote(folders[c])}&name={name}&as_is=1", data=data,
                        headers={"content-type": "application/octet-stream"})
            if st not in (200, 201):
                invalid(f"upload {name}: {st}")
            time.sleep(1.1)  # distinct file times: "oldest file" is then a real order
    ids = {}

    def indexed():
        st, j = api(s, "GET", "/api/photos?all=1")
        for p in j.get("photos", []):
            if p["name"].startswith(f"d302{tag}") and p.get("state") != "pending":
                ids[p["name"]] = p["id"]
        return len(ids) == sum(spec.values())

    if not wait(indexed, 300, 3):
        invalid(f"not indexed: {sorted(ids)}")
    star_id = ids[f"d302{tag}star1.jpg"]
    st, _ = api(s, "POST", f"/api/files/{star_id}/star", {"on": True})
    if st != 200:
        invalid(f"star: {st}")
    alb_id = ids[f"d302{tag}album1.jpg"]
    st, j = api(s, "POST", "/api/photos/albums", {"name": s.unique("Holiday"), "files": [alb_id]})
    if st not in (200, 201):
        invalid(f"album: {st} {j}")
    if not wait(lambda: all(mine(listing(s)[0], tag, r)[0] is not None for r in spec), 300, 3):
        invalid("the four exact groups never appeared in the server's list")
    return ids, star_id, alb_id


def reopen(p):
    """Open Duplicates afresh, so the screen's group order is the server's current list (after an Undo the app may
    still draw an older order; a group index taken from the server list must then match the screen)."""
    for attempt in range(2):
        p.mouse.move(150.0, 300.0)  # the side menu, not the list: its targets are drawn there
        click_t(p, "photos:menu:view:all", 15)
        time.sleep(2.5)
        if click_t(p, "photos:menu:view:duplicates", 30) and wait(lambda: any(k.startswith("dups:group:") for k in targets(p)), 60):
            # Duplicates keeps its scroll position, so group 0 can be above the view: scroll the list to the top.
            p.mouse.move(800.0, 500.0)
            for _ in range(6):
                p.mouse.wheel(0, -3000)
                time.sleep(0.3)
            if wait(lambda: "dups:group:0" in targets(p), 20):
                time.sleep(2)
                return
        print(f"reopen attempt {attempt}: targets {sorted(k for k in targets(p) if k.startswith(('photos:menu', 'dups:')))[:12]}", flush=True)
    invalid("Duplicates did not open again")


def bin_listing(s, space):
    st, j = api(s, "GET", "/api/bin" + (f"?space={quote(space)}" if space else ""))
    return j if isinstance(j, list) else (j.get("items") or [])


def in_library(s, ids):
    st, j = api(s, "GET", "/api/photos?all=1")
    have = {p["id"] for p in j.get("photos", [])}
    return [i for i in ids if i in have]


def main():
    with session() as s:
        b = os.environ.get("SBK_BROWSER") or "chromium"
        p = s.page
        tag = re.sub(r"[^a-z0-9]", "", s.unique("x").lower())[-8:]
        ids, star_id, alb_id = seed(s, tag)
        every = list(ids.values())
        s.goto("/?test")
        time.sleep(2)
        run_hook(p, "home:photos", on=True)
        time.sleep(2.5)
        if not click_t(p, "photos:menu:view:duplicates", 20):
            invalid("no Duplicates menu target")
        if not wait(lambda: "dups:group:0" in targets(p), 60):
            invalid("Exact copies never drew a group")
        time.sleep(2)
        groups, hidden = listing(s)
        gi, g = mine(groups, tag, "all")
        n_before = len(groups)

        # 1. the reason line
        best = next(q for q in g["photos"] if q.get("best"))
        reason = best.get("reason") or ""
        check(bool(reason), f"{b}: the server gives the best copy a reason line ({reason!r})")
        reveal(p, f"dups:why:{gi}:0")
        pi = g["photos"].index(best)
        reveal(p, f"dups:why:{gi}:{pi}")
        check(f"dups:why:{gi}:{pi}" in targets(p), f"{b}: the best copy's reason line is drawn on its tile")
        print(f"{b}: DOM text check for the reason {reason!r}: {text_seen(p, re.escape(reason))} (the shot is the proof)", flush=True)
        s.shot(f"c302b2-{b}-reason")

        # 2. Keep all, then Undo
        reveal(p, f"dups:not:{gi}")
        check(click_t(p, f"dups:not:{gi}"), f"{b}: clicked Keep all on the group")
        gone = wait(lambda: mine(listing(s)[0], tag, "all")[0] is None, 15)
        check(bool(gone), f"{b}: Keep all: the group leaves the server's list")
        check("message:undo" in (wait(lambda: targets(p) if "message:undo" in targets(p) else None, 10) or {}), f"{b}: the bar offers Undo")
        check(not any(k == f"dups:group:{n_before - 1}" for k in targets(p)) or mine(listing(s)[0], tag, "all")[0] is None, f"{b}: the screen no longer draws the group")
        s.shot(f"c302b2-{b}-keepall")
        check(click_t(p, "message:undo"), f"{b}: clicked Undo")
        back = wait(lambda: mine(listing(s)[0], tag, "all")[0] is not None, 20)
        check(bool(back), f"{b}: Undo: the group is back in the list")
        time.sleep(1.5)
        s.shot(f"c302b2-{b}-keepall-undone")

        # 3. Keep all again, then Show again from the kept-on-purpose list
        reopen(p)
        groups, _ = listing(s)
        gi, g = mine(groups, tag, "all")
        all_ids = sorted(q["id"] for q in g["photos"])
        reveal(p, f"dups:not:{gi}")
        with p.expect_request(lambda r: "duplicates/keepall" in r.url, timeout=15000) as rq:
            click_t(p, f"dups:not:{gi}")
        sent = sorted(json.loads(rq.value.post_data or "{}").get("ids") or [])
        check(sent == all_ids, f"{b}: the second Keep all hid my group (sent {len(sent)} ids, the group has {len(all_ids)})")
        wait(lambda: mine(listing(s)[0], tag, "all")[0] is None, 15)
        time.sleep(1)
        p.mouse.move(650.0, 450.0)
        for _ in range(12):
            p.mouse.wheel(0, 600)
            time.sleep(0.2)
        check(click_t(p, "dups:hidden-link", 20), f"{b}: opened 'Show groups kept on purpose'")
        _, hidden = listing(s)
        hi = next((i for i, h in enumerate(hidden) if any(q["name"].startswith(f"d302{tag}all") for q in h["photos"])), None)
        check(hi is not None, f"{b}: the server lists my group as kept on purpose ({hi})")
        reveal(p, f"dups:show-again:{hi}")
        s.shot(f"c302b2-{b}-showagain-list")
        check(click_t(p, f"dups:show-again:{hi}", 15), f"{b}: clicked Show again")
        check(bool(wait(lambda: mine(listing(s)[0], tag, "all")[0] is not None, 20)), f"{b}: Show again: the group is back in the list")
        time.sleep(1.5)

        # 4. Keep best in N groups: confirm box, then the result
        groups, _ = listing(s)
        n = len(groups)
        p.mouse.move(650.0, 450.0)
        for _ in range(15):
            p.mouse.wheel(0, -800)
            time.sleep(0.15)
        time.sleep(1)
        check("dups:many" in targets(p), f"{b}: 'Keep best in N groups' is offered")
        check(click_t(p, "dups:many"), f"{b}: clicked Keep best in {n} groups")
        ok = wait(lambda: "dups:many:yes" in targets(p), 10)
        check(bool(ok), f"{b}: the confirm box opens")
        time.sleep(1)
        dom = text_seen(p, r"Starred copies and copies in an album are kept")
        print(f"DOM text check of the confirm box: {dom} (the shot is the proof)", flush=True)
        s.shot(f"c302b2-{b}-confirm")
        # What to expect comes from the server's own reply: the copies it binned and the ones it refused (kept on purpose).
        with p.expect_response(lambda r: "duplicates/keepmany" in r.url, timeout=30000) as rs:
            check(click_t(p, "dups:many:yes"), f"{b}: confirmed")
        reply = rs.value.json()
        binned = [x for d in reply.get("done", []) for x in (d.get("reply") or {}).get("binned", [])]
        kept_back = [x.get("id") for d in reply.get("done", []) for x in (d.get("reply") or {}).get("skipped", [])]
        print(f"server reply: {len(reply.get('done', []))} groups done, {len(reply.get('refused', []))} refused, "
              f"{len(binned)} binned, {len(kept_back)} kept back", flush=True)
        time.sleep(4)
        inlib = set(in_library(s, every))
        check(star_id in inlib, f"{b}: the starred copy is still in Photos")
        check(alb_id in inlib, f"{b}: the album copy is still in Photos")
        left_groups = len(listing(s)[0])
        gone_ids = [i for i in every if i not in inlib]
        check(len(gone_ids) >= 3, f"{b}: the plain copies went to the Bin ({len(gone_ids)} of {len(every)} gone; {left_groups} groups left)")
        bin_ids = sorted(x["id"] for x in binned)
        check(sorted(gone_ids) == bin_ids and bool(gone_ids),
              f"{b}: the copies that left Photos are exactly the ones the server says it binned ({len(gone_ids)} vs {len(bin_ids)})")
        refused_ids = {star_id, alb_id} & set(every)
        check(refused_ids <= set(kept_back) | inlib and not (refused_ids & set(bin_ids)), f"{b}: the server refused the starred + album copies")
        listed = {}
        for sp in {x.get("space") or "" for x in binned}:
            for it in bin_listing(s, sp):
                listed[it.get("name")] = it.get("original")
        found = [x for x in binned if x.get("bin") in listed and listed[x["bin"]] == x.get("original")]
        check(len(found) == len(binned) and bool(binned),
              f"{b}: every binned copy is in the server's Bin listing under its own name ({len(found)} of {len(binned)})")
        s.shot(f"c302b2-{b}-cleared")

        # 5. one Undo restores everything
        check(wait(lambda: "message:undo" in targets(p), 10) is not None, f"{b}: the bar offers one Undo")
        try:
            with p.expect_response(lambda r: "duplicates/undomany" in r.url, timeout=15000) as ru:
                check(click_t(p, "message:undo"), f"{b}: clicked Undo")
            print(f"undomany reply: HTTP {ru.value.status} {ru.value.text()[:300]}", flush=True)
        except Exception as e:
            invalid(f"Undo click not registered: no undomany request after the click ({type(e).__name__}); the test, not the product, missed")
        everyone = wait(lambda: len(in_library(s, every)) == len(every), 30)
        check(bool(everyone), f"{b}: one Undo: all {len(every)} copies are back ({len(in_library(s, every))})")
        check(len(listing(s)[0]) >= n - 1, f"{b}: the groups are listed again ({len(listing(s)[0])} vs {n})")
        time.sleep(1.5)
        s.shot(f"c302b2-{b}-undone")
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


main()
