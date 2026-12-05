#!/usr/bin/env python3
"""Card #260 slice 3 real input: Photos > Duplicates > Look-alikes: summary line, Compare details, Keep toast, Undo,
Info's "+ Added from <folder>" note, and a Keep refused in a view-only folder. Chromium + Firefox, 1280 and 640 wide, dark.
Run:  python3 testing/card260_dups_keep.py <TESTN> [chromium|firefox]   (ships itself to the browser box; seeds itself).
Per width it seeds 3 copies of one picture (same pixels, different files) in 3 folders: Kept (biggest, taken 1 Aug 2023, camera),
Place (place + taken 10 Jun 2024), Caption (a caption, no taken date). Then: summary line; Compare details (oldest date preselected,
time-zone note, "Not offered" line); override the date -> Save -> summary updates; Keep -> toast; the other copies are in the Bin;
Undo (clicked in the bar) -> all back, kept copy has no added details; Keep again -> kept copy's Info shows "+ Added from" and
the "Details added" box. 1280 only: bob (non-owner) sees ada's view-only copy; Keep with it as best copy is refused with the server's words.
Shots: ~/.cache/starbase-shots/b260c."""
import io
import json
import os
import re
import sys
import time
from urllib.parse import quote

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + str(what)[:300], flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def jpg(seed, size, comment, date=None, gps=False, make=None):
    from PIL import Image, ImageDraw
    import random
    r = random.Random(seed)
    img = Image.new("RGB", size, (r.randrange(256), r.randrange(256), r.randrange(256)))
    d = ImageDraw.Draw(img)
    for _ in range(40):
        x, y = r.randrange(size[0] - 120), r.randrange(size[1] - 90)
        d.ellipse([x, y, x + 110, y + 80], fill=(r.randrange(256), r.randrange(256), r.randrange(256)))
    ex = Image.Exif()
    sub = {}
    if date:
        sub[0x9003] = date
    if sub:
        ex[0x8769] = sub
    if make:
        ex[0x010F], ex[0x0110] = make
    if gps:
        ex[0x8825] = {1: "N", 2: (51.0, 53.0, 7.0), 3: "W", 4: (1.0, 45.0, 17.0)}
    b = io.BytesIO()
    img.save(b, "JPEG", quality=90, exif=ex, comment=b"x" * comment)
    return b.getvalue()


def tg(s):
    try:
        return s.snapshot("targets") or {}
    except Exception:
        return {}


def look(s):
    try:
        return s.snapshot("home.photos.dups.look") or {}
    except Exception:
        return {}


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


def seed(s, tag, seedno):
    """Three copies in three new folders of ada's. Returns {role: (folder, name)}."""
    s.sign_in("ada")
    fol = {}
    for role in ("Kept", "Place", "Caption"):
        st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique(role + ' ' + tag))}")
        assert st in (200, 201), f"folder {role}: {st}"
        fol[role] = j["path"]
    api(s, "POST", "/api/photos/enable?folder=ada")
    spec = {
        "Kept": dict(size=(1800, 1200), comment=40000, date="2023:08:01 10:00:00", make=("Canon", "EOS R7")),
        "Place": dict(size=(1800, 1200), comment=20000, date="2024:06:10 12:00:00", gps=True),
        "Caption": dict(size=(1800, 1200), comment=1000),
    }
    out = {}
    for role, kw in spec.items():
        size = kw.pop("size"); comment = kw.pop("comment")
        name = f"dk{tag}-{role.lower()}.jpg"
        st, _ = api(s, "POST", f"/api/files?folder={quote(fol[role])}&name={name}&as_is=1", data=jpg(seedno, size, comment, **kw),
                    headers={"content-type": "application/octet-stream"})
        assert st in (200, 201), f"upload {role}: {st}"
        out[role] = (fol[role], name)
    ids = {}
    t0 = time.time()
    while time.time() - t0 < 300 and len(ids) < 3:
        st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
        for p in j.get("photos", []):
            if p["name"].startswith(f"dk{tag}-") and p.get("state") != "pending":
                ids[p["name"]] = p["id"]
        time.sleep(2)
    assert len(ids) == 3, f"not indexed: {ids}"
    cid = ids[out["Caption"][1]]
    st, j = api(s, "GET", f"/api/photos/info/{cid}")
    st, j2 = api(s, "PUT", f"/api/photos/info/{cid}", {"title": "", "caption": "Sunset at the lake", "labels": ["Bikes", "Family"], "subject": "", "copyright": "", "artist": "", "licence": ""},
                 headers={"If-Match": str(j.get("etag", "none"))})
    assert st == 200, f"caption save {st} {j2}"
    # the caption and labels must be in the index before the page asks (a stale preview made runs flake)
    kid = ids[out["Kept"][1]]
    others = [i for n, i in ids.items() if i != kid]
    for _ in range(60):
        st, pj = api(s, "POST", "/api/photos/duplicates/preview", {"keep": kid, "others": others})
        if "Sunset at the lake" in json.dumps(pj) and "Bikes" in json.dumps(pj):
            break
        time.sleep(2)
    else:
        raise AssertionError("caption and labels never reached the index")
    t0 = time.time()
    while time.time() - t0 < 600:
        st, j = api(s, "GET", "/api/photos/lookalikes?folder=ada")
        for g in j.get("groups") or []:
            if len([p for p in g["photos"] if p["name"].startswith(f"dk{tag}-")]) == 3:
                return out, ids
        time.sleep(5)
    raise AssertionError("no look-alike group of the three copies after 600 s")


def mine(s, tag):
    for i, g in enumerate(look(s).get("groups") or []):
        if sum(p["name"].startswith(f"dk{tag}-") for p in g["photos"]) == 3:
            return i, g
    return None, None


def open_looks(s, w):
    s.pg.set_viewport_size({"width": 1280, "height": 900})
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    if not check(bool(tab), f"{w}: Look-alikes tab drawn"):
        return False
    s.click_text(tab); time.sleep(0.5)
    ok = s.wait_for(lambda: look(s).get("groups"), secs=60)
    time.sleep(2)
    if w != 1280:
        s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(2.5)
    return bool(ok)


def reveal(s, key):
    """Wheel the list until target `key` is on screen (never a guessed position)."""
    for _ in range(40):
        y = (tg(s).get(key) or [0, 0])[1]
        if 140 < y < 700:
            return True
        anchor = tg(s).get("look:group:0") or [s.pg.viewport_size["width"] / 2, 450]
        s.pg.mouse.move(float(anchor[0]), 450.0); s.pg.mouse.wheel(0, 300 if y >= 700 or y == 0 else -300); time.sleep(0.5)
    return False


def run(s, b, w, tag, seedno):
    pre = f"{b} {w}"
    out, ids = seed(s, tag, seedno)
    if not open_looks(s, w):
        return
    gi, g = None, None
    t0 = time.time()
    while time.time() - t0 < 60 and gi is None:
        gi, g = mine(s, tag); time.sleep(1)
    if not check(gi is not None, f"{pre}: my group of three copies is listed"):
        return
    names = [p["name"] for p in g["photos"]]
    check(names[0].endswith("-kept.jpg"), f"{pre}: the biggest copy (Kept) is the best copy {names}")
    # A copy with labels is left unticked on purpose ("Left: has labels", lookalike_route::why_not);
    # the person ticks it, as the design's "moved 2 to the bin" assumes.
    ci = next((i for i, p in enumerate(g["photos"]) if p["name"].endswith("-caption.jpg")), None)
    cp = g["photos"][ci] if ci is not None else {}
    check(not cp.get("ticked") and cp.get("why_not") == "Left: has labels", f"{pre}: the labelled copy says 'Left: has labels' ({cp.get('why_not')})")
    if ci is not None and not cp.get("ticked"):
        reveal(s, f"look:tick:{gi}:{ci}"); s.click_text(f"look:tick:{gi}:{ci}"); time.sleep(1)
    gi2, g2 = mine(s, tag)
    check(g2 is not None and all(p["ticked"] for p in g2["photos"][1:]), f"{pre}: ticking it puts both other copies in the bin list")
    time.sleep(2)
    gi, g = mine(s, tag)
    reveal(s, f"look:summary:{gi}")
    sm = " | ".join(g.get("summary") or [])
    check("Keeping adds:" in sm and "caption" in sm and "place" in sm, f"{pre}: summary line says what Keep adds ({sm})")
    check("Date taken differs" in sm and "(best copy)" in sm, f"{pre}: summary says the date differs, keeping the oldest ({sm})")
    s.shot(f"c260-{b}-{w}-group")
    # Compare details
    s.click_text(f"look:compare:{gi}")
    ok = s.wait_for(lambda: tg(s).get("look:cmp") and (look(s).get("compare") or {}).get("group") == gi, secs=10)
    if not check(bool(ok), f"{pre}: Compare details opens"):
        return
    time.sleep(1)
    t = tg(s)
    check("look:cmp:date:0" in t and "look:cmp:date:1" in t, f"{pre}: Compare lists both dates as choices")
    check("look:cmp:notoffered" in t, f"{pre}: Compare has the 'Not offered' line (saved date of the copy with no taken date)")
    check("look:cmp:place:0" in t and "look:cmp:caption:0" in t, f"{pre}: Compare lists place and caption")
    check("look:cmp:labels:0" in t, f"{pre}: Compare has the Labels row (chips for the labels the copies carry)")
    s.shot(f"c260-{b}-{w}-compare")
    s.click_text("look:cmp:date:1"); time.sleep(0.6)
    s.click_text("look:cmp:save")
    ok = s.wait_for(lambda: not look(s).get("compare") and mine(s, tag)[1] and mine(s, tag)[1].get("choose"), secs=10)
    check(bool(ok), f"{pre}: override saved ({mine(s, tag)[1] and mine(s, tag)[1].get('choose')})")
    ok = s.wait_for(lambda: "10 Jun 2024" in " ".join((mine(s, tag)[1] or {}).get("summary") or []) or "2024" in " ".join((mine(s, tag)[1] or {}).get("summary") or []), secs=15)
    check(bool(ok), f"{pre}: summary shows the overridden date ({(mine(s, tag)[1] or {}).get('summary')})")
    # Keep
    gi = mine(s, tag)[0]
    ntot = len(look(s)["groups"])
    reveal(s, f"look:keep:{gi}")
    s.click_text(f"look:keep:{gi}")
    kept = s.wait_for(lambda: (look(s).get("kept") or {}).get("text"), secs=20)
    text = kept or ""
    check(bool(re.fullmatch(r"Kept 1 copy, moved 2 to the bin\. Added .+ to the kept copy\.", text)) and "place" in text and "caption" in text, f"{pre}: Keep toast ({text!r})")
    check(bool(s.wait_for(lambda: mine(s, tag)[0] is None, secs=15)), f"{pre}: group gone after Keep")
    s.shot(f"c260-{b}-{w}-toast")
    st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
    left = [p["name"] for p in j.get("photos", []) if p["name"].startswith(f"dk{tag}-")]
    check(left == [out["Kept"][1]], f"{pre}: only the kept copy is left in Photos {left}")
    st, j = api(s, "GET", "/api/bin")
    bt = json.dumps(j)
    check(out["Place"][1] in bt and out["Caption"][1] in bt, f"{pre}: the other two copies are in the Bin")
    # Undo (real click on the bar)
    und = s.wait_for(lambda: tg(s).get("message:undo") or tg(s).get("message-bar:action"), secs=5)
    if check(bool(und), f"{pre}: Undo offered in the toast"):
        s.click_text("message:undo" if "message:undo" in tg(s) else "message-bar:action"); time.sleep(3)
    ok = s.wait_for(lambda: mine(s, tag)[0] is not None, secs=60)
    check(bool(ok), f"{pre}: Undo: the group of three is back")
    st, j = api(s, "GET", "/api/photos?folder=ada&sub=1")
    left = sorted(p["name"] for p in j.get("photos", []) if p["name"].startswith(f"dk{tag}-"))
    check(len(left) == 3, f"{pre}: Undo: all three copies are back {left}")
    st, j = api(s, "GET", f"/api/photos/info/{ids[out['Kept'][1]]}")
    info = j.get("info") or {}
    check(not info.get("caption") and not j.get("details_added"), f"{pre}: Undo: kept copy has no added details ({info.get('caption')!r}, {j.get('details_added')})")
    # Keep again, then Info of the kept copy (the labelled copy is unticked again after Undo: tick it)
    gi, g = mine(s, tag)
    if not check(g is not None, f"{pre}: group listed again for the second Keep"):
        return
    ci = next((i for i, p in enumerate(g["photos"]) if p["name"].endswith("-caption.jpg")), None)
    if ci is not None and not g["photos"][ci]["ticked"]:
        reveal(s, f"look:tick:{gi}:{ci}"); s.click_text(f"look:tick:{gi}:{ci}"); time.sleep(1)
    gi, g = mine(s, tag)
    check(all(p["ticked"] for p in g["photos"][1:]), f"{pre}: both other copies ticked for the second Keep")
    reveal(s, f"look:keep:{gi}")
    s.click_text(f"look:keep:{gi}")
    kept = s.wait_for(lambda: (look(s).get("kept") or {}).get("text"), secs=20)
    check(bool(kept), f"{pre}: second Keep ({kept!r})")
    s.wait_for(lambda: mine(s, tag)[0] is None, secs=15)
    s.hook("home:photos:folder", path=out["Kept"][0]); time.sleep(4)
    s.hook("home:photos:open", index=0); time.sleep(2)
    if not s.snapshot("home.photos.viewer.info"):
        s.click_text("viewer:info")
    ok = s.wait_for(lambda: tg(s).get("viewer:info:added:place") and tg(s).get("viewer:info:added:caption"), secs=15)
    check(bool(ok), f"{pre}: Info shows '+ Added from' under place and caption")
    check("viewer:info:keptbox" in tg(s), f"{pre}: Info shows the 'Details added when you kept this copy' box")
    rows = dict(s.snapshot("home.photos.viewer.info_rows") or [])
    check("Sunset at the lake" in json.dumps(rows), f"{pre}: Info has the added caption ({str(rows)[:120]})")
    s.shot(f"c260-{b}-{w}-info")
    s.key("Escape")


def readonly(s, b, w=1280):
    """bob (not the server's owner) sees ada's view-only copy; with it as best copy Keep is refused."""
    made = []
    try:
        _readonly(s, b, w, made)
    finally:  # leave nothing shared with bob for later runs
        for pa in made:
            s.sign_in("ada")
            st, _ = api(s, "POST", f"/api/folders/sharing?path={quote(pa)}", {"people": {}})
            print(f"{b} {w} view-only: clean-up: ada stops sharing {pa} (status {st})", flush=True)


def _readonly(s, b, w, made):
    pre = f"{b} {w} view-only"
    # Pixels unique to this run AND width: identical bytes from earlier runs are one picture to the server (grouped by
    # content hash), so a fixed seed made old copies (other names) stand for the new ones on a used server.
    tag = s.unique("ro")[-6:] + str(w)
    seed = f"card260-ro-{tag}"
    s.sign_in("ada")
    st, j = api(s, "POST", f"/api/folders?path=ada&name={quote(s.unique('Shared ro'))}")
    pa = j["path"]
    made.append(pa)
    s.sign_in("bob")
    st, j = api(s, "POST", f"/api/folders?path=bob&name={quote(s.unique('Bobs'))}")
    pb = j["path"]
    for p, size_c in ((pb, 40000),):
        pass
    s.sign_in("ada")
    api(s, "POST", f"/api/files?folder={quote(pa)}&name=ro{tag}-a.jpg&as_is=1", data=jpg(seed, (1800, 1200), 1000), headers={"content-type": "application/octet-stream"})
    api(s, "POST", f"/api/folders/sharing?path={quote(pa)}", {"people": {"bob": "view"}})
    api(s, "POST", f"/api/photos/enable?folder={quote(pa)}")
    s.sign_in("bob")
    api(s, "POST", f"/api/files?folder={quote(pb)}&name=ro{tag}-b.jpg&as_is=1", data=jpg(seed, (1800, 1200), 40000, date="2023:08:01 10:00:00"), headers={"content-type": "application/octet-stream"})
    # Photos only lists the one folder bob picked: a run before this one left his pick on an old folder, so pick the new one FIRST
    # (enabling a folder outside the pick is refused 403 by design: photo_allowed in sharing.rs).
    st, _ = api(s, "PUT", "/api/library-roots", {"my_files": None, "photos": {"folder": "/" + pb.split("/")[-1]}})
    st, _ = api(s, "POST", f"/api/photos/enable?folder={quote(pb)}")
    check(st == 200, f"{pre}: bob turns Photos on for his own folder (status {st})")
    t0 = time.time(); found = None; slow = []
    while time.time() - t0 < 600 and not found:
        t1 = time.time()
        try:
            st, j = api(s, "GET", "/api/photos/lookalikes?folder=" + quote(pb))
        except Exception as e:  # a stalled request: record when and how long, then ask again
            st, j = 0, {}
            slow.append(f"{time.strftime('%H:%M:%S', time.gmtime(t1))}Z stalled {time.time() - t1:.1f}s ({str(e)[:60]})")
        took = time.time() - t1
        if took > 2:
            slow.append(f"{time.strftime('%H:%M:%S', time.gmtime(t1))}Z {took:.1f}s status {st} checking {j.get('checking')}")
        found = any(len([p for p in g["photos"] if f"ro{tag}-" in p["name"]]) == 2 for g in j.get("groups") or [])
        if not found:
            time.sleep(2)
    print(f"{pre}: lookalikes after library-roots: found in {time.time() - t0:.1f}s; slow calls: {slow or 'none'}", flush=True)
    if not check(bool(found), f"{pre}: bob's group of his copy + ada's view-only copy exists"):
        return
    s.pg.set_viewport_size({"width": 1280, "height": 900})  # the menu is drawn at full width; narrow it after the tab is open (as the main flow does)
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    if not s.wait_for(lambda: "photos:menu:view:duplicates" in tg(s), secs=20):
        s.shot(f"c260-{b}-{w}-ro-nomenu")
        check(False, f"{pre}: Photos menu drawn for bob ({[k for k in tg(s) if k.startswith('photos')][:12]})")
        return
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    s.click_text(tab); time.sleep(1)
    gi = None
    t0 = time.time()
    while time.time() - t0 < 60 and gi is None:
        for i, g in enumerate(look(s).get("groups") or []):
            if sum(f"ro{tag}-" in p["name"] for p in g["photos"]) == 2:
                gi = i
        time.sleep(1)
    if not check(gi is not None, f"{pre}: group listed"):
        return
    if w != 1280:
        s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(2.5)
    g = look(s)["groups"][gi]
    ri = next(i for i, p in enumerate(g["photos"]) if p["name"].endswith("-a.jpg"))
    if ri != 0:
        reveal(s, f"look:best:{gi}:{ri}"); s.click_text(f"look:best:{gi}:{ri}"); time.sleep(1)
    sm = " ".join(look(s)["groups"][gi].get("summary") or [])
    check("Can't add details" in sm, f"{pre}: summary says details can't be added ({sm})")
    reveal(s, f"look:keep:{gi}")
    s.shot(f"c260-{b}-{w}-ro-before")
    s.click_text(f"look:keep:{gi}"); time.sleep(4)
    s.shot(f"c260-{b}-{w}-ro-refused")
    names = []
    for f in (pb, pa):  # bob's copy is in his folder, ada's in hers (shared with him view-only)
        st, j = api(s, "GET", "/api/photos?folder=" + quote(f) + "&sub=1")
        names += [p["name"] for p in j.get("photos", []) if f"ro{tag}-" in p["name"]]
    check(sorted(names) == [f"ro{tag}-a.jpg", f"ro{tag}-b.jpg"], f"{pre}: nothing changed, both copies still there {names}")
    st, j = api(s, "POST", "/api/photos/duplicates/keep", {"keep": g["photos"][ri]["id"], "others": [p["id"] for i, p in enumerate(g["photos"]) if i != ri], "choose": {}})
    check(st == 403 and "only view" in json.dumps(j), f"{pre}: server refuses with its message ({st} {j})")
    check(not (look(s).get("kept") or {}).get("text") or "Kept" not in look(s)["kept"]["text"], f"{pre}: no 'Kept' toast on screen ({look(s).get('kept')})")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x not in ("--remote", "--ro")]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.pg.set_default_navigation_timeout(90000)
            for n, w in enumerate((1280, 640) if "ONLYRO" not in os.environ and "--ro" not in sys.argv else ()):
                tag = f"{int(time.time()) % 1000000}{n}"
                run(s, b, w, tag, int(time.time()) % 100000 + n)
            for w in (1280, 640):
                s.sign_in("ada")
                readonly(s, b, w)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        from starbase_ui import ship_and_run
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c260", shots_to=os.path.expanduser("~/.cache/starbase-shots/b260c")))
