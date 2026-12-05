#!/usr/bin/env python3
"""Card #199 PR-b real input: Photos > Duplicates > Look-alikes, Chromium + Firefox, 1280 / 960 / 640 wide (always dark).
Seed (from this machine, test server URL):
  ~/.cache/starbase-venv/bin/python testing/card199-photos-lookalikes-input.py --seed URL PASSWORD
  -> enables Photos on ada's My files (the Duplicates view works per folder), folder look199: original + smaller + re-saved (q40) + turned + mirrored + warm filter, a second picture + its
     smaller copy, one unrelated picture; the turned copy goes in an album (it must never be ticked).
     Card 207: five identical copies (same pixels, different bytes: copy-1..5.jpg, copy-5 the biggest file) must
     become ONE group of five with copy-5 on top; the seed checks it through the API and fails otherwise.
Run:  python3 testing/card199-photos-lookalikes-input.py <TESTN> [chromium|firefox]  (ships itself to the browser box).
Checks (hook snapshot home.photos.dups.look, real xdotool clicks):
 1. per width: tab:Look-alikes is drawn, groups load, shot (for the mockup side-by-side).
 2. 1280: the album picture is not ticked (why_not set); untick a ticked picture -> "Keep best, bin N" drops by 1,
    tick again; Keep best -> group goes -> message-bar Undo -> after reload the same ids are back in a group;
    Not duplicates -> hidden list + link -> Show again -> group back; tap a picture -> the viewer opens.
 3. smoke (640): wheel-scroll the list (screen changes), click the search box and type (query matches).
Missing data FAILS (never a silent pass). Exit 1 on any FAIL. Shots: ~/.cache/starbase-shots/b199b."""
import os
import sys
import time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
FAILS = []


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def make(out):
    from PIL import Image, ImageDraw, ImageEnhance, ImageOps
    os.makedirs(out, exist_ok=True)

    def scene(seed, size):
        img = Image.new("RGB", size, ((seed * 70) % 200 + 30, 90, 160))
        d = ImageDraw.Draw(img)
        for i in range(40):
            x, y = (i * 53 * seed) % (size[0] - 200), (i * 97 + seed * 31) % (size[1] - 160)
            d.ellipse([x, y, x + 180, y + 140], fill=((i * 41 * seed) % 255, (i * 73) % 255, (i * 29 + seed) % 255))
        return img

    img = scene(1, (2400, 1600))
    img.save(f"{out}/original.jpg", quality=95)
    img.resize((1200, 800)).save(f"{out}/smaller.jpg", quality=85)
    img.save(f"{out}/resaved.jpg", quality=40)
    img.rotate(90, expand=True).save(f"{out}/turned.jpg", quality=90)
    ImageOps.mirror(img).save(f"{out}/mirrored.jpg", quality=90)
    ImageEnhance.Color(img).enhance(1.8).save(f"{out}/warm.jpg", quality=90)
    two = scene(3, (2000, 1500))
    two.save(f"{out}/beach.jpg", quality=95)
    two.resize((800, 600)).save(f"{out}/beach-small.jpg", quality=80)
    Image.new("RGB", (1600, 1200), (200, 40, 40)).save(f"{out}/other.jpg")
    # Card 207: identical pixels, different files (a longer comment makes a bigger file: copy-5 is best).
    same = scene(5, (1800, 1200))
    for i in range(1, 6):
        same.save(f"{out}/copy-{i}.jpg", quality=90, comment=b"x" * (i * 2000))


def seed(url, password):
    import tempfile
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from seed import Client, q
    c = Client(url)
    c.call("POST", "api/login", {"username": "ada", "password": password})
    folder = c.call("POST", "api/folders?" + q(name="look199")).get("path") or "look199"
    with tempfile.TemporaryDirectory() as tmp:
        make(tmp)
        names = sorted(os.listdir(tmp))
        for n in names:
            with open(os.path.join(tmp, n), "rb") as f:
                c.call("POST", "api/files?" + q(folder=folder, name=n, as_is=1), f.read(), "application/octet-stream")
    c.call("POST", "api/photos/enable?" + q(folder=folder))
    c.call("POST", "api/photos/enable?" + q(folder="ada"))
    t0 = time.time()
    rows = {}
    while time.time() - t0 < 300:
        rows = {p["name"]: p for p in c.call("GET", "api/photos?" + q(folder=folder, sub=1)).get("photos", [])}
        if all(n in rows and rows[n]["state"] != "pending" for n in names):
            break
        time.sleep(2)
    assert "turned.jpg" in rows, f"turned.jpg not indexed: {sorted(rows)}"
    alb = c.call("POST", "api/photos/albums", {"name": "Holiday", "files": [rows["turned.jpg"]["id"]]})
    print("album", alb)
    while time.time() - t0 < 600:
        g = c.call("GET", "api/photos/lookalikes?" + q(folder="ada")).get("groups") or []
        copies = [grp for grp in g if any(p["name"].startswith("copy-") for p in grp["photos"])]
        if g and copies:
            print(f"look-alike groups: {len(g)} after {time.time() - t0:.0f}s")
            names = [[p["name"] for p in grp["photos"]] for grp in copies]
            print("identical copies:", names)
            if len(copies) != 1 or len(names[0]) != 5 or names[0][0] != "copy-5.jpg":
                sys.exit("FAIL: five identical copies are not one group with copy-5.jpg on top")
            return
        time.sleep(5)
    sys.exit("FAIL: no look-alike groups after 600 s")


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


def open_looks(s, b, w):
    s.pg.set_viewport_size({"width": w, "height": 900})
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    if not check(bool(tab), f"{b} {w}: Look-alikes tab drawn"):
        return False
    s.click_text(tab)
    time.sleep(0.5)
    ok = s.wait_for(lambda: look(s).get("groups"), secs=60)
    check(bool(ok), f"{b} {w}: look-alike groups listed ({len(look(s).get('groups') or [])})")
    time.sleep(2)  # thumbnails settle
    s.shot(f"c199-{b}-{w}-lookalikes")
    layout(s, b, w)
    return bool(ok)


def layout(s, b, w):
    """Fix PR #466 round 2: tiles wrap inside the group card, the Best copy badge sits on the picture with
    the words below it, and each row's "Make best copy" links share one baseline."""
    t = tg(s)
    try:
        sz = s.snapshot("target_sizes") or {}
    except Exception:
        sz = {}
    g = t.get("look:group:0"); gs = sz.get("look:group:0")
    pics = {k: v for k, v in t.items() if k.startswith("look:pic:0:")}
    if not check(bool(g and gs and pics), f"{b} {w}: group 0 and its pictures have targets"):
        return
    right = g[0] + gs[0] / 2
    check(all(v[0] + 90 <= right + 1 for v in pics.values()), f"{b} {w}: every picture of group 0 inside the card (wraps)")
    # No overlap (verify 2026-12-02: the badge/tick rows moved the row cursor back, tiles ~108 px apart over 180 px pictures):
    # pictures on one row are a whole tile (180 px) plus a gap apart, every gap the same.
    by_row = {}
    for v in pics.values():
        by_row.setdefault(round(v[1]), []).append(v[0])
    steps = [b2 - a2 for xs in by_row.values() for a2, b2 in zip(sorted(xs), sorted(xs)[1:])]
    check(bool(steps) and min(steps) >= 180 and max(steps) - min(steps) < 1.5, f"{b} {w}: tiles do not overlap, equal gaps {steps}")
    # Verify 2026-12-02 (640 wide): the "could free" chip ran under "Not duplicates"; the actions must clear it by 8 px
    # or sit on their own row below it.
    fr, nd = t.get("look:free:0"), t.get("look:not:0")
    check(bool(fr and nd and "look:free:0" in sz and "look:not:0" in sz), f"{b} {w}: group 0 'could free' chip and 'Not duplicates' drawn")
    if fr and nd and "look:free:0" in sz and "look:not:0" in sz:
        f_right, f_bottom = fr[0] + sz["look:free:0"][0] / 2, fr[1] + sz["look:free:0"][1] / 2
        n_left, n_top = nd[0] - sz["look:not:0"][0] / 2, nd[1] - sz["look:not:0"][1] / 2
        check(n_left - f_right >= 8 or n_top >= f_bottom, f"{b} {w}: header actions clear the chips (gap {round(n_left - f_right, 1)}, below {n_top >= f_bottom})")
    # Card 259: every line under a copy (tick label, "Left: ..." / "Stays: shared with you" note) stays inside
    # its own 180 px column (it ran into the next tile).
    ticks = {k: v for k, v in t.items() if (k.startswith("look:tick:0:") or k.startswith("look:note:0:")) and k in sz}
    for k, v in ticks.items():
        pic = t.get("look:pic:0:" + k.rsplit(":", 1)[1])
        if pic:
            col_left, col_right = pic[0] - 90, pic[0] + 90
            check(v[0] - sz[k][0] / 2 >= col_left - 1 and v[0] + sz[k][0] / 2 <= col_right + 1, f"{b} {w}: {k} note inside its column")
    badge, p0 = t.get("look:badge:0"), t.get("look:pic:0:0")
    check(bool(badge and p0) and abs(badge[1] - p0[1]) < 60, f"{b} {w}: Best copy badge on the first picture")
    rows = {}
    for k, v in t.items():
        if k.startswith("look:best:0:"):
            pic = t.get("look:pic:0:" + k.rsplit(":", 1)[1])
            if pic:
                rows.setdefault(round(pic[1]), []).append(v[1])
    check(bool(rows) and all(max(r) - min(r) < 1.5 for r in rows.values()), f"{b} {w}: Make best copy links level per row {rows}")
    # Verify 2026-12-02: a wrapped row started 8 px under the row above's links; it must start one tile gap (16 px) below.
    ys = sorted(rows)
    if len(ys) >= 2:
        gaps = []
        for y0, y1 in zip(ys, ys[1:]):
            link_bottom = max(t[k][1] + sz.get(k, [0, 0])[1] / 2 for k in t if k.startswith("look:best:0:") and round(t.get("look:pic:0:" + k.rsplit(":", 1)[1], [0, -1])[1]) == y0)
            pic_top = min(v[1] - sz.get(k, [0, 0])[1] / 2 for k, v in pics.items() if round(v[1]) == y1)
            gaps.append(round(pic_top - link_bottom, 1))
        check(all(14.5 <= g2 <= 20 for g2 in gaps), f"{b} {w}: wrapped rows start a tile gap below the row above {gaps}")
    else:
        print(f"INFO {b} {w}: group 0 fits on one row, row gap not measured here")


def identical(s, b):
    """Card 207 in the UI: the five identical copies are ONE group, copy-5 first with the badge and a why-text;
    unticking one copy drops Keep best by one; Not duplicates hides the whole group, Show again brings it back."""
    def ci():
        gs = look(s).get("groups") or []
        return next((i for i, g in enumerate(gs) if any(p["name"].startswith("copy-") for p in g["photos"])), None)
    i = ci()
    if not check(i is not None, f"{b}: identical copies group listed"):
        return
    g = look(s)["groups"][i]
    names = [p["name"] for p in g["photos"]]
    check(len(names) == 5 and all(n.startswith("copy-") for n in names) and names[0] == "copy-5.jpg", f"{b}: copies = one group of five, copy-5 first {names}")
    first = g["photos"][0]
    check(bool(first.get("best")) and bool(first.get("reason")) and first["reason"] != "Best copy", f"{b}: copy-5 is best with a why-text ({first.get('reason')!r})")
    t = tg(s)
    badge, p0 = t.get(f"look:badge:{i}"), t.get(f"look:pic:{i}:0")
    check(bool(badge and p0) and abs(badge[1] - p0[1]) < 60, f"{b}: best-copy badge on copy-5 ({badge}, {p0})")
    for _ in range(12):  # bring the copies group into view (wheel over the list, never guessed positions)
        y = (tg(s).get(f"look:pic:{i}:0") or [0, 0])[1]
        if 120 < y < 600:
            break
        anchor = tg(s).get("look:group:0") or p0
        s.pg.mouse.move(float(anchor[0]), 450.0); s.pg.mouse.wheel(0, 250 if y >= 600 else -250); time.sleep(0.6)
    t = tg(s)
    check(120 < (t.get(f"look:pic:{i}:0") or [0, 0])[1] < 820, f"{b}: copies group in view ({t.get(f'look:pic:{i}:0')})")
    s.shot(f"c207-{b}-1280-copies")
    n0 = g["bin_n"]
    j = next((k for k, p in enumerate(g["photos"]) if p["ticked"]), None)
    if not check(j is not None and n0 == 4, f"{b}: four copies ticked for the bin (bin_n={n0})"):
        return
    s.click_text(f"look:tick:{i}:{j}")
    check(bool(s.wait_for(lambda: look(s)["groups"][ci()]["bin_n"] == n0 - 1, secs=5)), f"{b}: untick a copy drops Keep best {n0}->{n0 - 1}")
    s.click_text(f"look:tick:{i}:{j}")
    check(bool(s.wait_for(lambda: look(s)["groups"][ci()]["bin_n"] == n0, secs=5)), f"{b}: tick again restores {n0}")
    h0, g0 = len(look(s).get("hidden") or []), len(look(s)["groups"])
    s.click_text(f"look:not:{i}")
    check(bool(s.wait_for(lambda: ci() is None and len(look(s)["groups"]) == g0 - 1 and len(look(s).get("hidden") or []) == h0 + 1, secs=10)),
          f"{b}: Not duplicates moves the copies group to the hidden list")
    if tg(s).get("message-bar:close"):
        s.click_text("message-bar:close"); time.sleep(1)
    s.click_text("look:hidden-link"); time.sleep(1)
    hid = look(s).get("hidden") or []
    hi = next((k for k, h in enumerate(hid) if any(p["name"].startswith("copy-") for p in h["photos"])), None)
    if not check(hi is not None and len(hid[hi]["photos"]) == 5, f"{b}: hidden list holds the five copies"):
        return
    s.click_text(f"look:show-again:{hi}")
    ok = s.wait_for(lambda: ci() is not None and len(look(s)["groups"][ci()]["photos"]) == 5 and len(look(s).get("hidden") or []) == h0, secs=10)
    check(bool(ok), f"{b}: Show again brings the copies back as one group of five")
    s.pg.reload(wait_until="commit"); time.sleep(4)
    open_looks(s, b, 1280)


def actions(s, b):
    w = 1280
    gs = look(s)["groups"]
    pics = [p for g in gs for p in g["photos"]]
    turned = [p for p in pics if p["name"] == "turned.jpg"]
    check(bool(turned), f"{b}: turned.jpg (in an album) is in a group")
    if turned:
        check(not turned[0]["ticked"] and bool(turned[0]["why_not"]), f"{b}: album picture never ticked ({turned[0]})")
    print("KINDS", [(g["kind"], [(p["name"], p["reason"], p["ticked"]) for p in g["photos"]]) for g in gs], flush=True)
    # Card 204: the best copy's second line says why it was chosen ("Biggest · has place"), not "Best copy" again.
    bests = [p for p in pics if p.get("best")]
    check(bool(bests) and all(p["reason"] and p["reason"] != "Best copy" for p in bests), f"{b}: best copy says why ({[p['reason'] for p in bests]})")
    g = gs[0]
    n0 = g["bin_n"]
    ticked = [i for i, p in enumerate(g["photos"]) if p["ticked"]]
    if not check(bool(ticked), f"{b}: group 0 has ticked pictures ({g})"):
        return
    s.click_text(f"look:tick:0:{ticked[0]}")
    check(bool(s.wait_for(lambda: look(s)["groups"][0]["bin_n"] == n0 - 1, secs=5)), f"{b}: untick drops Keep best count {n0}->{n0 - 1}")
    s.click_text(f"look:tick:0:{ticked[0]}")
    check(bool(s.wait_for(lambda: look(s)["groups"][0]["bin_n"] == n0, secs=5)), f"{b}: tick again restores the count")
    ids = {p["id"] for p in look(s)["groups"][0]["photos"] if p["ticked"]}
    groups0 = len(look(s)["groups"])
    s.click_text("look:keep:0")
    check(bool(s.wait_for(lambda: len(look(s).get("groups") or []) == groups0 - 1, secs=10)), f"{b}: Keep best removes the group")
    undo = s.wait_for(lambda: tg(s).get("message:undo") or tg(s).get("message-bar:action"), secs=10)
    if check(bool(undo), f"{b}: Undo offered after Keep best"):
        s.click_text("message:undo" if "message:undo" in tg(s) else "message-bar:action"); time.sleep(3)
    s.pg.reload(wait_until="commit"); time.sleep(4)
    if not open_looks(s, b, w):
        return
    back = s.wait_for(lambda: ids <= {p["id"] for gg in look(s).get("groups", []) for p in gg["photos"]}, secs=60)
    check(bool(back), f"{b}: Undo brings the binned pictures back into a group")
    h0 = len(look(s).get("hidden") or [])
    s.click_text("look:not:0")
    check(bool(s.wait_for(lambda: len(look(s).get("hidden") or []) == h0 + 1 and tg(s).get("look:hidden-link"), secs=10)),
          f"{b}: Not duplicates hides the group + shows the link")
    # The "Marked as not duplicates / Undo" bar floats over the bottom of the list (where this link is):
    # close it first, as a user would (it also times out by itself).
    if tg(s).get("message-bar:close"):
        s.click_text("message-bar:close"); time.sleep(1)
    s.click_text("look:hidden-link"); time.sleep(1)
    s.shot(f"c199-{b}-1280-hidden")
    s.click_text("look:show-again:0")
    check(bool(s.wait_for(lambda: len(look(s).get("hidden") or []) == h0, secs=10)), f"{b}: Show again brings it back")
    # Group 0 (the five copies, two rows) can sit above the view after Show again: wheel the list back to the top first.
    s.pg.mouse.move(float((tg(s).get("look:group:0") or [640, 0])[0]), 450.0); s.pg.mouse.wheel(0, -4000); time.sleep(1)
    check(80 < (tg(s).get("look:pic:0:1") or [0, -1])[1] < 860, f"{b}: group 0 pictures in view before tapping ({tg(s).get('look:pic:0:0')})")
    s.click_text("look:pic:0:0"); time.sleep(2)
    v = s.snapshot("home.photos.viewer")
    check(v is not None, f"{b}: tapping a picture opens the viewer ({str(v)[:80]})")
    s.key("Escape"); time.sleep(1)
    s.click_text("look:pic:0:1"); time.sleep(2)
    check(s.snapshot("home.photos.viewer") is not None, f"{b}: tapping a second (not best) picture opens the viewer")
    s.shot(f"c199-{b}-1280-viewer")
    s.key("Escape"); time.sleep(1)


def smoke(s, b):
    if not open_looks(s, b, 1280):
        return
    s.pg.set_viewport_size({"width": 640, "height": 900}); time.sleep(2)
    t = tg(s).get("look:group:0")
    if not check(t is not None, f"{b} smoke: a group to scroll over"):
        return
    before = s.pg.screenshot()
    s.pg.mouse.move(float(t[0]), float(t[1])); s.pg.mouse.wheel(0, 600); time.sleep(1)
    check(s.pg.screenshot() != before, f"{b} smoke: wheel scrolls the look-alike list")
    s.pg.mouse.wheel(0, -3000); time.sleep(0.6)
    s.click_text("photo-search"); s.pg.keyboard.type("beach", delay=40); time.sleep(1.2)
    check(s.snapshot("home.photos.query") == "beach", f"{b} smoke: typing reaches search ({s.snapshot('home.photos.query')!r})")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            if open_looks(s, b, 1280):
                for w in (960, 640):  # the narrow side menu has no view list: open at 1280, then narrow the window
                    s.pg.set_viewport_size({"width": w, "height": 900}); time.sleep(2.5)
                    check(bool(look(s).get("groups")) and "look:group:0" in tg(s), f"{b} {w}: groups still drawn")
                    s.shot(f"c199-{b}-{w}-lookalikes")
                    layout(s, b, w)
                s.pg.set_viewport_size({"width": 1280, "height": 900}); time.sleep(1.5)
                identical(s, b)
                actions(s, b)
            smoke(s, b)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--seed" in sys.argv:
        i = sys.argv.index("--seed")
        seed(sys.argv[i + 1], sys.argv[i + 2])
    elif "--remote" in sys.argv:
        main()
    else:
        from starbase_ui import ship_and_run
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c199", shots_to=os.path.expanduser("~/.cache/starbase-shots/b207")))
