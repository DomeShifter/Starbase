#!/usr/bin/env python3
"""Card #199 part 3 real input: cropped and colour-changed copies show in Photos > Duplicates > Look-alikes (AI tags on).
Seed (from this machine, test server URL; ada must be the server owner, she turns AI tags on):
  ~/.cache/starbase-venv/bin/python testing/card199c-photos-crops-input.py --seed URL PASSWORD
  -> folder crop199 in ada's My files: scene.jpg (original), scene-crop50.jpg (its middle, about half the area cut),
     scene-bw.jpg (black and white), scene-crop30-bw.jpg (card 204: a corner crop, about 30% cut, ALSO turned black
     and white with the plain average of red, green and blue, not our mix), other.jpg (an unrelated picture). AI tags on;
     waits until the API shows one group with "Cropped (about N% cut)" (N 40-60), "Colours changed" and
     "Cropped (about N% cut), black and white" (N 20-40), other.jpg in no group. FAILS otherwise.
Run:  python3 testing/card199c-photos-crops-input.py <TESTN> [chromium|firefox]  (ships itself to the browser box).
Checks (hook snapshot home.photos.dups.look, real clicks): the Look-alikes tab lists the group with both labels, both
edited copies ticked for the Bin; untick one -> bin_n drops by 1; smoke: wheel-scroll the list, click search and type.
Missing data FAILS (never a silent pass). Exit 1 on any FAIL. Shots: ~/.cache/starbase-shots/b199c."""
import os
import re
import sys
import time

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
FAILS = []
NAMES = ["other.jpg", "scene-bw.jpg", "scene-crop30-bw.jpg", "scene-crop50.jpg", "scene.jpg"]


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def make(out):
    from PIL import Image, ImageDraw, ImageOps
    os.makedirs(out, exist_ok=True)
    img = Image.new("RGB", (2400, 1600), (60, 110, 170))
    d = ImageDraw.Draw(img)
    d.rectangle([0, 1100, 2400, 1600], fill=(70, 130, 60))  # a field under a sky
    for i in range(60):
        x, y = (i * 211) % 2200, (i * 137) % 1400
        d.ellipse([x, y, x + 60 + i * 3, y + 40 + i * 2], fill=((i * 41) % 255, (i * 73) % 255, (i * 29) % 255))
        d.line([x, y, (x + 400) % 2400, (y + 300) % 1600], fill=(255 - i * 3, i * 4, 120), width=6)
    img.save(f"{out}/scene.jpg", quality=95)
    k = 0.7071  # keep 70.7% of each side = half the area
    w, h = int(2400 * k), int(1600 * k)
    img.crop(((2400 - w) // 2, (1600 - h) // 2, (2400 - w) // 2 + w, (1600 - h) // 2 + h)).save(f"{out}/scene-crop50.jpg", quality=92)
    ImageOps.grayscale(img).convert("RGB").save(f"{out}/scene-bw.jpg", quality=92)
    k = 0.8367  # card 204: keep 83.7% of each side (about 30% of the area cut), top-left corner
    corner = img.crop((0, 0, int(2400 * k), int(1600 * k)))
    px = [((p[0] + p[1] + p[2]) // 3) for p in corner.getdata()]
    avg = Image.new("L", corner.size)
    avg.putdata(px)
    avg.convert("RGB").save(f"{out}/scene-crop30-bw.jpg", quality=92)
    o = Image.new("RGB", (2000, 1500), (230, 200, 90))
    ImageDraw.Draw(o).rectangle([300, 300, 1500, 1200], fill=(20, 20, 120))
    o.save(f"{out}/other.jpg", quality=90)


def api_check(groups):
    m = {}
    for g in groups:
        for p in g.get("photos", []):
            m[p["name"]] = (g.get("key"), p.get("reason", ""), p.get("ticked"))
    crop, bw, cbw = m.get("scene-crop50.jpg"), m.get("scene-bw.jpg"), m.get("scene-crop30-bw.jpg")
    ok = check(crop is not None and bw is not None and "scene.jpg" in m, f"API: scene, crop and black-and-white grouped ({m})")
    if check(cbw is not None, f"API: the black-and-white crop is grouped too (card 204) ({m})"):
        n = re.match(r"Cropped \(about (\d+)% cut\), black and white$", cbw[1])
        check(bool(n) and 20 <= int(n.group(1)) <= 40, f"API: black-and-white crop label {cbw[1]!r}")
        check(cbw[0] == m["scene.jpg"][0], "API: black-and-white crop in the same group as scene.jpg")
    if ok:
        n = re.match(r"Cropped \(about (\d+)% cut\)", crop[1])
        check(bool(n) and 40 <= int(n.group(1)) <= 60, f"API: crop label {crop[1]!r}")
        check(bw[1] == "Colours changed", f"API: black-and-white label {bw[1]!r}")
        check(crop[0] == bw[0] == m["scene.jpg"][0], "API: one group (star round scene.jpg)")
        check(crop[2] is True and bw[2] is True, "API: edited copies ticked for the Bin (D1)")
    check("other.jpg" not in m, "API: other.jpg in no group")
    return ok


def seed(url, password):
    import tempfile
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    from seed import Client, q
    c = Client(url)
    c.call("POST", "api/login", {"username": "ada", "password": password})
    folder = c.call("POST", "api/folders?" + q(name="crop199")).get("path") or "crop199"
    with tempfile.TemporaryDirectory() as tmp:
        make(tmp)
        for n in NAMES:
            with open(os.path.join(tmp, n), "rb") as f:
                c.call("POST", "api/files?" + q(folder=folder, name=n, as_is=1), f.read(), "application/octet-stream")
    c.call("POST", "api/photos/enable?" + q(folder="ada"))
    print("tags on:", c.call("POST", "api/photos/tags", {"on": True}))
    # Start the picture model download now, so no hand step is needed (owner only).
    print("model download:", c.call("POST", "api/photos/tags/models", {}))
    t0, last = time.time(), None
    while time.time() - t0 < 1500:
        t = c.call("GET", "api/photos/tags")
        r = c.call("GET", "api/photos/lookalikes?" + q(folder="ada"))
        now = (t.get("progress"), (t.get("download") or {}).get("got"), r.get("checking"), r.get("ai_tags"), len(r.get("groups") or []))
        if now != last:
            print(f"{time.time() - t0:.0f}s tags {now[0]} dl {now[1]} checking {now[2]} ai {now[3]} groups {now[4]}", flush=True)
            last = now
        names = {p["name"] for g in r.get("groups") or [] for p in g.get("photos", [])}
        if {"scene-crop50.jpg", "scene-bw.jpg", "scene-crop30-bw.jpg"} <= names:
            break
        time.sleep(5)
    check(r.get("ai_tags") == "on", f"API: ai_tags on ({r.get('ai_tags')})")
    api_check(r.get("groups") or [])
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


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


def scene_group(s):
    for i, g in enumerate(look(s).get("groups") or []):
        if any(p["name"] == "scene.jpg" for p in g["photos"]):
            return i, g
    return None, None


def run(s, b):
    s.pg.set_viewport_size({"width": 1280, "height": 900})
    s.open("drive"); time.sleep(1); s.hook("home:photos", on=True); time.sleep(2.5)
    s.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
    tab = s.wait_for(lambda: next((k for k in tg(s) if k.startswith("tab:Look-alikes")), None), secs=15)
    if not check(bool(tab), f"{b}: Look-alikes tab drawn"):
        return
    s.click_text(tab)
    s.wait_for(lambda: scene_group(s)[1], secs=60)
    i, g = scene_group(s)
    if not check(g is not None, f"{b}: scene group listed ({len(look(s).get('groups') or [])} groups)"):
        return
    time.sleep(2)
    s.shot(f"c199c-{b}-lookalikes")
    why = {p["name"]: p for p in g["photos"]}
    crop, bw = why.get("scene-crop50.jpg"), why.get("scene-bw.jpg")
    check(crop is not None and re.match(r"Cropped \(about \d+% cut\)$", crop["reason"] or "") is not None, f"{b}: crop label on screen ({crop and crop['reason']!r})")
    check(bw is not None and bw["reason"] == "Colours changed", f"{b}: colour label on screen ({bw and bw['reason']!r})")
    check(bool(crop and crop["ticked"] and bw and bw["ticked"]), f"{b}: edited copies ticked")
    cbw = why.get("scene-crop30-bw.jpg")
    for k, p in enumerate(g["photos"]):  # card 204: every reason fits its tile (it was clipped at 180 px)
        wr = (s.snapshot("target_sizes") or {}).get(f"look:why:{i}:{k}")
        check(wr is not None and wr[0] <= 180.5 and wr[1] <= 2 * 16 + 2, f"{b}: reason of {p['name']} fits its tile (w, h {wr})")
    check(cbw is not None and re.match(r"Cropped \(about \d+% cut\), black and white$", cbw["reason"] or "") is not None, f"{b}: black-and-white crop label on screen ({cbw and cbw['reason']!r})")
    n0 = g["bin_n"]
    t = tg(s)
    pi = next((j for j, p in enumerate(g["photos"]) if p["name"] == "scene-crop50.jpg"), None)
    key = f"look:tick:{i}:{pi}" if pi is not None and f"look:tick:{i}:{pi}" in t else None
    if check(key is not None, f"{b}: tick box target for the cropped copy ({[k for k in t if k.startswith('look:tick')][:4]})"):
        s.click_text(key); time.sleep(1)
        check(scene_group(s)[1]["bin_n"] == n0 - 1, f"{b}: untick -> bin {n0} -> {scene_group(s)[1]['bin_n']}")
        s.click_text(key); time.sleep(1)
        check(scene_group(s)[1]["bin_n"] == n0, f"{b}: tick again -> bin {n0}")
    # smoke: wheel over the list, click the search box and type
    gt = tg(s).get(f"look:group:{i}")
    if check(gt is not None, f"{b} smoke: group target"):
        before = s.pg.screenshot()
        s.pg.mouse.move(float(gt[0]), float(gt[1])); s.pg.mouse.wheel(0, 600); time.sleep(1)
        check(s.pg.screenshot() != before, f"{b} smoke: wheel scrolls the look-alike list")
        s.pg.mouse.wheel(0, -3000); time.sleep(0.6)
    s.click_text("photo-search"); s.pg.keyboard.type("scene", delay=40); time.sleep(1.2)
    check(s.snapshot("home.photos.query") == "scene", f"{b} smoke: typing reaches search ({s.snapshot('home.photos.query')!r})")


def main():
    from starbase_ui import Session
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn, browsers = int(a[0]), (a[1:] or ["chromium", "firefox"])
    for b in browsers:
        with Session(b, testn=testn, outdir="shots", theme="dark") as s:
            s.sign_in("ada")
            run(s, b)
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
        sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c199c", shots_to=os.path.expanduser("~/.cache/starbase-shots/b199c")))
