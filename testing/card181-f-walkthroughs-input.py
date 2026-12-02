#!/usr/bin/env python3
"""Real-input walk-throughs of card 181 (spec rows V1-V6), Chromium + Firefox, 1280 and 960 wide (Photos is dark).
Run (Pillow needed for the GPS pictures, so the starbase venv):
    ~/.cache/starbase-venv/bin/python testing/card181-f-walkthroughs-input.py <TESTN> [chromium|firefox] --faces DIR
DIR holds face pictures named <person><n>.jpg (aldrin0.jpg ...), at least 2 people x 3 pictures. Server: FEATURES=ml,
ada is the owner, bob is a second account, ada's library already has pictures (seed.py --set gps and --set dates).
Ships itself + its pictures to the browser box (starbase_ui.ship_and_run); shots come back to
~/.cache/starbase-shots/a181f. Exit 1 on any FAIL; missing data FAILS (never a silent pass).
Per browser, as ada, at 1280 and then 960:
 V1 Upload: click `photos:upload`, then `photos:upload:files` and answer the file picker with 3 new pictures (own
    bytes per pass, taken in one month of 2011, with GPS: London, Paris, Tokyo). All 3 reach the library (api).
    Search "<Month> 2011": the 3 are in the results and every result is from that month. Search the first word of
    one picture's place (as the server named it): that picture is in the results.
 V6 Search at this width (same searches): count line == tiles, the folder switch is hidden, the search box's left
    edge is the content panel's (300 at 1280, 260 at 960); X clears and the switch is back.
 V2 People: open People (side menu); click `people:enable` when shown (faces off). Faces group (FEATURES=ml);
    the first unnamed person is named once (title click + type); open the named person: tiles == their count.
    `people:back`. Type the name in the search: a People suggestion; click it: tiles == their count.
 V3 Places: open Places, List (`places:switch-list`), click the first `places:card:*`: its pictures show;
    `album:back` returns to the cards.
 V5 Undo: tick day 0, Move to the Bin, `message:undo` brings them back; again with Ctrl+Z (row 12).
 V4 (owner half) Albums: album "Family" (3 pictures, made through the api, earlier ones deleted), opened and
    shared with bob as Viewer through the Share dialog (`pill-Share`, `albumshare:add`, Done).
Then, per browser, bob in a second browser (own context, own sign-in) at 1280 and 960: Albums lists "Family"
(Viewer, 3); opening it shows 3 pictures; no Delete album / Move to the Bin anywhere (tick a picture: the bar has
no Bin; Delete key leaves 3).
Every screen: ALIGN checks (measured from hook rects: search box left edge at the panel edge; the first picture
and the count line share a left edge, |dx| <= 2) and one shot (c181f-<browser>-<width>-<view>.png) for the
mockup side-by-side (frames F5-F7); 640 wide: library + search shots only. Smoke: tick click, search typing and a
wheel scroll of the grid each take effect."""
import glob, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, dig, ship_and_run

FAILS = []
NAME = "Walker Aldrin"
ALBUM = "Family"
MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"]
PASSES = [("chromium", 1280, 3), ("chromium", 960, 4), ("firefox", 1280, 5), ("firefox", 960, 6)]  # month of 2011 per pass
GPS = [("london", 51.5007, -0.1246), ("paris", 48.8584, 2.2945), ("tokyo", 35.6586, 139.7454)]


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def tg(s):
    return snap(s, "targets")


def ph(s):
    return snap(s, "home.photos")


def count(s):
    return int(ph(s).get("count") or 0)


def names(s):
    return [p.get("name") for p in (ph(s).get("items") or [])]


def line(s):
    cl = ph(s).get("countLines") or []
    return cl[0] if cl else ""


def plural(n):
    return "1 picture" if n == 1 else f"{n} pictures"


def wait(cond, secs=10, every=0.4):
    end = time.time() + secs
    while time.time() < end:
        if cond():
            return True
        time.sleep(every)
    return False


def box(s, name):
    """(left, top, width, height) of a hook target, or None."""
    c, z = tg(s).get(name), snap(s, "target_sizes").get(name)
    if not c or not z:
        return None
    return (float(c[0]) - float(z[0]) / 2, float(c[1]) - float(z[1]) / 2, float(z[0]), float(z[1]))


def align(s, what, w, search=True, tiles=True):
    """Measured left edges on this screen (ALIGN_CHECK). Missing parts FAIL."""
    if search:
        sb = box(s, "photo-search")
        edge = 300.0 if w >= 1100 else 260.0  # foldertree::left_width
        if check(sb is not None, f"{what}: search box rect present"):
            check(abs(sb[0] - edge) <= 2, f"{what}: search box left x={sb[0]:.1f}, panel x={edge}")
    if tiles:
        t0, cl = box(s, "photos:tile:0"), box(s, "photos:scope:count")
        if check(t0 is not None and cl is not None, f"{what}: first picture + count line rects present"):
            check(abs(t0[0] - cl[0]) <= 2, f"{what}: first picture x={t0[0]:.1f}, count line x={cl[0]:.1f} (one left edge)")


def shot(s, b, w, view):
    s.shot(f"c181f-{b}-{w}-{view}")


def open_photos(s):
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2)
    wait(lambda: "photos:tile:0" in tg(s), 40)


def search(s, text):
    if (ph(s).get("query") or "") and "photo-search:clear" in tg(s):
        s.click_text("photo-search:clear"); time.sleep(1)
    s.click_text("photo-search"); s.pg.keyboard.type(text, delay=40); time.sleep(2.5)


def clear_search(s, b, w):
    if check("photo-search:clear" in tg(s), f"{b} {w}: clear X shown"):
        s.click_text("photo-search:clear"); time.sleep(1.5)
        check(not (ph(s).get("query") or ""), f"{b} {w}: X emptied the search")
        check("photos:menu:folders" in tg(s), f"{b} {w}: folder switch back after clearing")


def api_photos(s):
    return s.pg.request.get(f"{s.base}/api/photos?all=1").json().get("photos") or []


def v1_v6(s, b, w, month):
    files = sorted(glob.glob(f"v1-{b}-{w}-*.jpg"))
    if not check(len(files) == 3, f"{b} {w} V1: 3 pictures to upload ({files})"):
        return
    want = {os.path.basename(f) for f in files}
    open_photos(s)
    align(s, f"{b} {w} library", w); shot(s, b, w, "library")
    s.click_text("photos:upload"); time.sleep(0.8)
    if not check("photos:upload:files" in tg(s), f"{b} {w} V1: Upload photos row shown"):
        return
    s.upload([os.path.abspath(f) for f in files], target="photos:upload:files")
    time.sleep(4)
    print(f"INFO {b} {w} V1 upload state: {ph(s).get('upload')}", flush=True)
    got = lambda: {p.get("name") for p in api_photos(s)} & want
    check(wait(lambda: got() == want, 60, 2), f"{b} {w} V1: all 3 uploads in the library ({sorted(got())})")
    open_photos(s)
    # By date (V1) + the search screen (V6).
    q = f"{MONTHS[month - 1]} 2011"
    search(s, q)
    n = count(s)
    check(want <= set(names(s)), f"{b} {w} V1: search {q!r} finds the 3 ({sorted(want - set(names(s)))} missing)")
    taken = [str(p.get("taken") or "") for p in (ph(s).get("items") or [])]
    check(n > 0 and all(t.startswith(f"2011-{month:02d}") or t.startswith(f"2011:{month:02d}") for t in taken),
          f"{b} {w} V1: every result is from {q} ({taken[:5]})")
    check(n > 0 and line(s) == plural(n), f"{b} {w} V6: count line {line(s)!r} == tiles {n}")
    check("photos:menu:folders" not in tg(s), f"{b} {w} V6: folder switch hidden while searching")
    align(s, f"{b} {w} search", w); shot(s, b, w, "search-date")
    clear_search(s, b, w)
    # By a place word: the server's own place name for the London picture.
    mine = {p.get("name"): p for p in api_photos(s) if p.get("name") in want}
    lon = next((p for nm, p in mine.items() if "london" in nm), None)
    place = ((lon or {}).get("gps") or {}).get("place") or ""  # api: gps.place
    if check(bool(place), f"{b} {w} V1: the London upload has a place name ({place!r})"):
        word = place.replace(",", " ").split()[0]
        search(s, word)
        check(lon.get("name") in names(s), f"{b} {w} V1: search {word!r} finds {lon.get('name')} ({count(s)} results)")
        check(line(s) == plural(count(s)), f"{b} {w} V6: count line {line(s)!r} == tiles {count(s)}")
        align(s, f"{b} {w} search place", w); shot(s, b, w, "search-place")
        clear_search(s, b, w)


def pe(s):
    return snap(s, "home.photos.people")


def seed_faces(s, b):
    """ada's face pictures (shipped from --faces) into one folder, Photos on for it (setup through the api; identical
    bytes are deduped, so the second browser adds nothing)."""
    import urllib.parse
    q = lambda x: urllib.parse.quote(x, safe="")
    files = sorted(f for f in glob.glob("*.jpg") if not f.startswith("v1-"))
    r = s.pg.request.post(f"{s.base}/api/folders?path={s.user}&name=Faces%20c181f")
    folder = (r.json() if r.ok else {}).get("path") or f"{s.user}/Faces c181f"
    ok = all(s.pg.request.post(f"{s.base}/api/files?name={q(f)}&as_is=1&folder={q(folder)}", data=open(f, "rb").read()).ok for f in files)
    en = s.pg.request.post(f"{s.base}/api/photos/enable?folder={q(folder)}").ok
    check(len(files) >= 6 and ok and en, f"{b} V2: {len(files)} face pictures seeded into {folder!r}")
    # The face models are a one-off download on a fresh server (setup, as photos_people_input.py): people:enable
    # needs them; the click itself stays the real-input step.
    st = lambda: s.pg.request.get(f"{s.base}/api/photos/faces").json()
    if st().get("missing"):
        s.pg.request.post(f"{s.base}/api/photos/faces/models", data="{}", headers={"Content-Type": "application/json"})
    check(wait(lambda: not st().get("missing"), 600, 5), f"{b} V2: face models on the server ({st().get('missing')})")


def v2(s, b, w):
    open_photos(s)
    s.click_text("photos:menu:view:people"); time.sleep(2.5)
    if "people:enable" in tg(s):
        s.click_text("people:enable"); time.sleep(2)
        # In a browser the button opens Settings > Photos at Face recognition (people.rs StateClick::Settings):
        # flip that switch, close Settings, back to People.
        if "settings:faces" in tg(s):
            s.click_text("settings:faces"); time.sleep(2); s.key("Escape"); time.sleep(1)
            if "photos:menu:view:people" in tg(s):
                s.click_text("photos:menu:view:people"); time.sleep(2)
        check(wait(lambda: pe(s).get("on") is True, 30), f"{b} {w} V2: people:enable turned face finding on")
    if not check(pe(s).get("on") is True, f"{b} {w} V2: face finding is on ({ {k: pe(s).get(k) for k in ('on', 'missing')} })"):
        return
    if pe(s).get("missing"):
        check(wait(lambda: not s.pg.request.get(f"{s.base}/api/photos/people").json().get("missing"), 400, 5), f"{b} {w} V2: face models downloaded")
    have = lambda: len(pe(s).get("named") or []) + len(pe(s).get("groups") or [])
    if not check(wait(have, 420, 5), f"{b} {w} V2: faces grouped into people (FEATURES=ml, --faces pictures)"):
        return
    shot(s, b, w, "people")
    named = lambda: [n["name"] for n in (pe(s).get("named") or [])]
    if NAME not in named():
        s.click_text(f"person:{len(named())}"); time.sleep(2)
        s.click_text("people:title"); time.sleep(1)
        s.pg.keyboard.type(NAME, delay=40); s.key("Return"); time.sleep(2)
        s.click_text("people:back"); time.sleep(1.5)
        check(wait(lambda: NAME in named(), 20), f"{b} {w} V2: person named {NAME!r}")
    if NAME not in named():
        return
    k = named().index(NAME); want = int(pe(s)["named"][k].get("count") or 0)
    s.click_text(f"person:{k}"); time.sleep(3)
    check(want > 0 and wait(lambda: count(s) == want, 15), f"{b} {w} V2: person page shows their {want} pictures ({count(s)})")
    align(s, f"{b} {w} person", w, search=True, tiles=False); shot(s, b, w, "person")
    s.click_text("people:back"); time.sleep(1.5)
    search(s, NAME.split()[0])
    sug = [c for c in (ph(s).get("suggestions") or []) if c.get("group") == "People" and c.get("label") == NAME]
    if check(bool(sug), f"{b} {w} V2: typing the name suggests the person ({ph(s).get('suggestions')})"):
        s.click_text(f"photos:suggest:{sug[0]['key']}"); time.sleep(2.5)
        check(wait(lambda: count(s) == want, 15), f"{b} {w} V2: the person chip finds their {want} pictures ({count(s)})")
        shot(s, b, w, "search-person")
    if "photo-search:clear" in tg(s):
        s.click_text("photo-search:clear"); time.sleep(1)
    for c in (ph(s).get("chips") or []):
        if f"photos:chip:{c['key']}" in tg(s):
            s.click_text(f"photos:chip:{c['key']}"); time.sleep(1)  # a chip click removes it


def v3(s, b, w):
    m = lambda: snap(s, "home.photos.map")
    open_photos(s)
    s.click_text("photos:menu:view:places"); time.sleep(2.5)
    if "places:switch-list" in tg(s):
        s.click_text("places:switch-list")
    check(wait(lambda: m().get("list") is True, 10), f"{b} {w} V3: Places in List")
    cards = sorted(k for k in tg(s) if k.startswith("places:card:"))
    if not check(bool(cards), f"{b} {w} V3: place cards (seed --set gps) {cards[:3]}"):
        return
    align(s, f"{b} {w} places list", w, tiles=False); shot(s, b, w, "places-list")
    s.click_text(cards[0])
    check(wait(lambda: count(s) > 0, 15), f"{b} {w} V3: {cards[0]} opens its pictures ({count(s)})")
    align(s, f"{b} {w} place", w, tiles=False); shot(s, b, w, "place")
    if check("album:back" in tg(s), f"{b} {w} V3: Back shown on the place"):
        s.click_text("album:back")
        check(wait(lambda: any(k.startswith("places:card:") for k in tg(s)), 10), f"{b} {w} V3: Back returns to the place cards")


JS_UNBIN = """async () => {
  const bin = await (await fetch('api/bin')).json();
  let n = 0;
  for (const b of bin) { if ((await fetch('api/bin/restore?name=' + encodeURIComponent(b.name), {method: 'POST'})).ok) n++; }
  return n;
}"""


def unbin(s, what):
    print(f"INFO {what}: restored {s.pg.evaluate(JS_UNBIN)} item(s) from the Bin", flush=True)


def v5(s, b, w, how):
    open_photos(s)
    before = count(s)
    if not check("photos:day:0" in tg(s), f"{b} {w} V5 {how}: day 0 tick shown"):
        return
    s.click_text("photos:day:0"); time.sleep(0.8)
    s.click_text("photos:sel:move-to-bin")
    gone = wait(lambda: snap(s, "home").get("undoWaiting") == 0 and count(s) < before)
    after = count(s)
    check(gone, f"{b} {w} V5 {how}: day moved to the Bin ({before} -> {after})")
    if how == "click":
        if not check("message:undo" in tg(s), f"{b} {w} V5: Undo shown in the note"):
            return
        shot(s, b, w, "binned")
        s.click_text("message:undo")
    else:
        check(ph(s).get("keysFree") is True, f"{b} {w} V5: keys free after the Bin")
        s.pg.keyboard.press("Control+z")
    check(wait(lambda: not snap(s, "home").get("undoing") and count(s) == before, 15),
          f"{b} {w} V5 {how}: Undo brings them back ({after} -> {count(s)}, want {before})")


def smoke(s, b, w):
    open_photos(s)
    t0 = box(s, "photos:tile:0")
    if check(t0 is not None, f"{b} {w} smoke: a tile to tick"):
        s.click_xy(t0[0] + 16, t0[1] + 16); time.sleep(0.6)
        check(dig(ph(s), "library", "selected") == 1, f"{b} {w} smoke: tick click selects 1")
        s.key("Escape")
    search(s, "zz"); check(ph(s).get("query") == "zz", f"{b} {w} smoke: typing reaches the search box")
    if "photo-search:clear" in tg(s):
        s.click_text("photo-search:clear"); time.sleep(1)
    tile = tg(s).get("photos:tile:0")
    if check(tile is not None, f"{b} {w} smoke: a tile to scroll over"):
        before = s.pg.screenshot()
        s.pg.mouse.move(float(tile[0]), float(tile[1])); s.pg.mouse.wheel(0, 900); time.sleep(1)
        check(s.pg.screenshot() != before, f"{b} {w} smoke: wheel scrolls the grid")
        s.pg.mouse.wheel(0, -3000); time.sleep(0.8)


def albums(s):
    return dig(s.snapshot(), "home", "photos", "albums", default={}) or {}


def to_albums(s):
    open_photos(s)
    s.click_text("Albums") if "Albums" in tg(s) else s.click_text("tab-Albums")
    time.sleep(2)


def v4_owner(s, b, w):
    ids = [p["id"] for p in api_photos(s)[:3]]
    if not check(len(ids) == 3, f"{b} {w} V4: 3 pictures for the album"):
        return
    for al in s.pg.request.get(f"{s.base}/api/photos/albums").json().get("albums") or []:
        if al.get("name") == ALBUM:
            s.pg.request.post(f"{s.base}/api/photos/albums/{al['id']}/delete", data={})
    check(s.pg.request.post(f"{s.base}/api/photos/albums", data={"name": ALBUM, "files": ids}).ok, f"{b} {w} V4: album made")
    to_albums(s)
    if not check(wait(lambda: f"album-card:{ALBUM}" in tg(s), 15), f"{b} {w} V4: {ALBUM} card shown"):
        return
    shot(s, b, w, "albums")
    s.click_text(f"album-card:{ALBUM}"); time.sleep(2)
    if not check(wait(lambda: "pill-Share" in tg(s), 10), f"{b} {w} V4: Share on the album"):
        return
    align(s, f"{b} {w} album", w, tiles=False)
    s.click_text("pill-Share")
    wait(lambda: dig(s.snapshot(), "home", "photos", "albums", "share", "loaded"), 15)
    if check("albumshare:add" in tg(s), f"{b} {w} V4: share dialog lists people to add"):
        s.click_text("albumshare:add"); shot(s, b, w, "share"); s.click_text("Done")
    role = lambda: next((m[1] for m in (albums(s).get("open") or {}).get("members", []) if m[0] == "bob"), None)
    check(wait(lambda: role() == "viewer", 15), f"{b} {w} V4: bob is a Viewer of {ALBUM} ({role()})")


def v4_bob(b):
    with Session(b, testn=TESTN, outdir="shots", theme="dark") as g:
        g.sign_in("bob")
        for w in (1280, 960):
            g.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
            to_albums(g)
            sh = albums(g).get("shared") or []
            fam = [c for c in sh if c.get("name") == ALBUM]
            if not check(bool(fam) and fam[0].get("role") == "viewer" and fam[0].get("count") == 3, f"{b} {w} V4 bob: {ALBUM} in Albums, Viewer, 3 ({sh})"):
                continue
            shot(g, b, w, "bob-albums")
            g.click_text(f"album-card:{ALBUM}")
            check(wait(lambda: len(dig(g.snapshot(), "home", "photos", "items") or []) == 3, 15), f"{b} {w} V4 bob: album shows 3 pictures")
            t = tg(g)
            owner = [x for x in ("pill-Delete album", "pill-Add photos", "album:more") if x in t]  # Viewer: greyed Share by design (albums.rs)
            print(f"INFO {b} {w} V4 bob sees: {owner}", flush=True)
            check(not owner, f"{b} {w} V4 bob: no owner buttons ({owner})")
            t0 = box(g, "photos:tile:0")
            if check(t0 is not None, f"{b} {w} V4 bob: a tile to tick"):
                g.click_xy(t0[0] + 16, t0[1] + 16); time.sleep(0.8)
                check("photos:sel:move-to-bin" not in tg(g), f"{b} {w} V4 bob: no Move to the Bin for a guest")
                g.key("Delete"); time.sleep(2)
                check(len(dig(g.snapshot(), "home", "photos", "items") or []) == 3, f"{b} {w} V4 bob: Delete key leaves 3")
                g.key("Escape")
            shot(g, b, w, "bob-album")


def main():
    global TESTN
    a = [x for x in sys.argv[1:] if x != "--remote"]
    TESTN, browsers = int(a[0]), [x for x in a[1:] if x in ("chromium", "firefox")] or ["chromium", "firefox"]
    only = next((x.split("=", 1)[1].split(",") for x in a if x.startswith("--only=")), None)
    on = lambda step: only is None or step in only
    for b in browsers:
        with Session(b, testn=TESTN, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            seed_faces(s, b)
            for (pb, w, month) in PASSES:
                if pb != b:
                    continue
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
                open_photos(s); unbin(s, f"{b} {w} start")
                try:
                    if on('v1_v6'):
                        v1_v6(s, b, w, month)
                    if on('v2'):
                        v2(s, b, w)
                    if on('v3'):
                        v3(s, b, w)
                    if on('v5'):
                        v5(s, b, w, "click")
                    if on('v5'):
                        v5(s, b, w, "ctrlz")
                    if on('smoke'):
                        smoke(s, b, w)
                    if on('v4_owner'):
                        v4_owner(s, b, w)
                finally:
                    unbin(s, f"{b} {w} end")
            s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(1.5)
            open_photos(s); shot(s, b, 640, "library")
            search(s, "2011"); shot(s, b, 640, "search")
        if on('v4_bob'):
            v4_bob(b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


def launcher():
    """Make each pass's 3 GPS pictures (own bytes: Photos dedups), ship them + the face pictures with the script."""
    import datetime, tempfile
    import fixtures
    a = sys.argv[1:]
    if "--faces" not in a:
        sys.exit("FAIL: --faces DIR is required (face pictures named <person><n>.jpg) for V2")
    faces = a[a.index("--faces") + 1]; rest = [x for x in a if x not in ("--faces", faces)]
    extra = {os.path.basename(f): open(f, "rb").read() for f in sorted(glob.glob(os.path.join(faces, "*.jpg")))}
    if len(extra) < 6:
        sys.exit(f"FAIL: {faces} has {len(extra)} face pictures, need 6+")
    tmp = tempfile.mkdtemp(prefix="c181f-")
    stamp = int(time.time()) % 100000
    for k, (b, w, month) in enumerate(PASSES):
        for i, (place, lat, lon) in enumerate(GPS):
            when = datetime.datetime(2011, month, 10 + i, 12, 0)
            p = f"{tmp}/v1-{b}-{w}-{place}.jpg"
            fixtures._save(fixtures._image(320, 240, stamp + 10 * k + i, f"{place} {b} {w} {stamp}"), p,
                           exif=fixtures.exif_bytes(taken=when, gps=(lat, lon)))
            extra[os.path.basename(p)] = open(p, "rb").read()
    sys.exit(ship_and_run(os.path.abspath(__file__), rest, "/tmp/c181f", extra=extra,
                          shots_to=os.path.expanduser("~/.cache/starbase-shots/a181f")))


TESTN = 0
if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        launcher()
