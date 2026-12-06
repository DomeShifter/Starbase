#!/usr/bin/env python3
# Last updated: 2026-12-04T23:31:25Z
"""Real-input check of card 98 slice 2 (photo editor: Detail + Fit / 100 %).
Run:  card98_detail_input.py http://<host>:<port> --browser chromium|firefox [--width 1280 --height 720] [--user ada --password adapassword]
Needs Pillow where it runs (makes a 2400x1600 photo, reads the saved copy). With real clicks and keys it checks:
1. Detail on the rail (key D too); each slider (Sharpen, Radius, Noise reduction, Vignette, Grain) changes the edits AND the picture.
2. Fit: the note's "View at 100 %" switches to 100 % (snapshot zoom "100", fullLoaded); the small map shows (photo_edit:map).
3. 100 %: dragging the picture pans (snapshot view x/y change); a click on the map moves the view; double-click goes back to Fit.
4. The Fit / 100 % switch (photo_edit:zoom:fit / :100) both ways.
5. Reset Detail puts all Detail sliders back at once; Undo in the message bar restores them.
6. Compare: click turns the original on and off.
7. Save copy, then the copy's pixels differ from the original's in the same region (the Detail is baked in).
8. Smoke: wheel over the panel, a key the editor takes (D), a click into the picture.
Shots: <browser>-<width>-c98d-*.png. LOOK at -100 against mockup v2-4 and -fit against v2-8."""
import base64, http.cookiejar, json, os, subprocess, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c98d", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/e98")))


class Api:
    def __init__(self, base, user, pw):
        self.base = base.rstrip("/") + "/"; self.op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()))
        self.call("POST", "api/login", {"username": user, "password": pw})
    def call(self, m, path, body=None, raw=False):
        data = body if isinstance(body, bytes) else (json.dumps(body).encode() if body is not None else None)
        rq = urllib.request.Request(self.base + path, data=data, method=m)
        if data is not None: rq.add_header("Content-Type", "application/octet-stream" if isinstance(body, bytes) else "application/json")
        with self.op.open(rq, timeout=60) as r: b = r.read()
        return b if raw else (json.loads(b) if b else {})


def arg(a, name, default):
    return a[a.index(name) + 1] if name in a else default


DETAIL = ["sharpen", "sharpen_radius", "noise", "vignette", "grain"]


def big_photo():
    from PIL import Image, ImageDraw
    import io
    im = Image.new("RGB", (2400, 1600), (200, 180, 140)); d = ImageDraw.Draw(im)
    for i in range(0, 2400, 60):
        d.rectangle([i, 0, i + 29, 1600], fill=(40 + i % 200, 90, 160)); d.line([0, i * 2 // 3, 2400, i], fill=(250, 250, 250), width=3)
    b = io.BytesIO(); im.save(b, "JPEG", quality=92); return b.getvalue()


def region_mean_diff(a, b):
    from PIL import Image, ImageChops
    import io
    x, y = Image.open(io.BytesIO(a)).convert("RGB"), Image.open(io.BytesIO(b)).convert("RGB")
    if x.size != y.size: return 999
    box = (1000, 600, 1400, 1000); d = ImageChops.difference(x.crop(box), y.crop(box)).getdata()
    return sum(sum(p) for p in d) / (3 * len(d))


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = arg(a, "--browser", "chromium")
    user = arg(a, "--user", "ada"); pw = arg(a, "--password", "adapassword")
    width = int(arg(a, "--width", "1280")); height = int(arg(a, "--height", "720")); tag = f"{br}-{width}"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    api = Api(base, user, pw); folder = f"c98d-{br}-{width}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    photo = big_photo()
    pid = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": "big.jpg", "as_is": 1}), photo)["id"]
    S = ui.Session(br, base=base, testn=24); S.sign_in(user); S.pg.set_viewport_size({"width": width, "height": height})
    S.open("drive"); S.pg.evaluate("localStorage.setItem('starbase_drive_dark', '1')"); S.open("drive"); time.sleep(2)
    ed = lambda: (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    tg = lambda: S.snapshot("targets") or {}
    edits = lambda: ed().get("edits") or {}
    S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:preview", id=pid); time.sleep(3)
    S.wait_for(lambda: "viewer:edit" in tg(), secs=15); S.click_text("viewer:edit")
    rec("editor opens", S.wait_for(lambda: ed().get("open") and ed().get("loaded"), secs=20), ed().get("open"))
    time.sleep(2)
    # 1. Detail tool and its sliders
    S.click_text("photo_edit:picture"); S.key("d")
    rec("key D opens Detail", S.wait_for(lambda: (ed().get("panel") or {}).get("current") == "detail", secs=5), ed().get("panel"))
    S.click_text("photo_edit:tool:detail")
    for k in DETAIL:
        before, renders = edits().get(k), ed().get("renders", 0)
        c = tg().get(f"photo_edit:slider:{k}")
        if c and c[1] > height - 50:  # below the window (960x640): scroll the panel until the slider is on screen
            S._at(c[0], height - 200)
            for _ in range(6):
                S.pg.mouse.wheel(0, 200); time.sleep(0.5); c = tg().get(f"photo_edit:slider:{k}")
                if c and c[1] <= height - 50: break
        sz = (S.snapshot("target_sizes") or {}).get(f"photo_edit:slider:{k}")
        if c and sz: S.click_xy(c[0] + sz[0] * 0.3, c[1])
        rec(f"slider {k} changes the edit", S.wait_for(lambda: edits().get(k) != before, secs=5), (before, edits().get(k), c, sz))
        rec(f"slider {k} redraws the picture", S.wait_for(lambda: ed().get("renders", 0) > renders, secs=5), ed().get("renders"))
    S._at(width - 200, 300); S.pg.mouse.wheel(0, -1500); time.sleep(0.7)
    S.shot(f"{tag}-c98d-fit")
    # 2. Fit note -> View at 100 %
    S.click_text("photo_edit:view_100")
    rec("View at 100 % switches", S.wait_for(lambda: ed().get("zoom") == "100", secs=5), ed().get("zoom"))
    rec("the full-size photo loads", S.wait_for(lambda: ed().get("fullLoaded"), secs=30), ed().get("fullLoaded"))
    rec("the small map shows", S.wait_for(lambda: "photo_edit:map" in tg(), secs=5), list(tg())[:5])
    time.sleep(1); S.shot(f"{tag}-c98d-100")
    # 3. Pan by dragging, map click, double-click back to Fit
    v0 = ed().get("view"); x, y = S.reach("photo_edit:picture", None)
    S.pg.mouse.move(x, y); S.pg.mouse.down(); S.pg.mouse.move(x - 200, y - 120, steps=8); S.pg.mouse.up(); time.sleep(1)
    rec("dragging pans", ed().get("view") and v0 and ed()["view"][:2] != v0[:2], (v0, ed().get("view")))
    v1 = ed().get("view"); m = tg().get("photo_edit:map"); msz = (S.snapshot("target_sizes") or {}).get("photo_edit:map")
    if m and msz: S.click_xy(m[0] - msz[0] * 0.4, m[1] - msz[1] * 0.4)
    rec("a click on the map moves the view", S.wait_for(lambda: ed().get("view") != v1, secs=5), (v1, ed().get("view")))
    S.pg.mouse.dblclick(x, y); rec("double-click goes back to Fit", S.wait_for(lambda: ed().get("zoom") == "fit", secs=5), ed().get("zoom"))
    # 4. The switch
    S.click_text("photo_edit:zoom:100"); rec("switch 100 %", S.wait_for(lambda: ed().get("zoom") == "100", secs=5), ed().get("zoom"))
    S.click_text("photo_edit:zoom:fit"); rec("switch Fit", S.wait_for(lambda: ed().get("zoom") == "fit", secs=5), ed().get("zoom"))
    # 5. Reset Detail + Undo
    before = {k: edits().get(k) for k in DETAIL}
    S.click_text("photo_edit:tool_reset:detail")
    rec("Reset Detail puts Detail back", S.wait_for(lambda: all(not edits().get(k) or k == "sharpen_radius" for k in DETAIL), secs=5), edits())
    S.click_text("photo_edit:undo_link")
    rec("Undo restores Detail", S.wait_for(lambda: {k: edits().get(k) for k in DETAIL} == before, secs=5), edits())
    # 6. Compare
    S.click_text("photo_edit:compare"); rec("Compare on", S.wait_for(lambda: ed().get("compareOn"), secs=5), ed().get("compareOn"))
    S.click_text("photo_edit:compare"); rec("Compare off", S.wait_for(lambda: not ed().get("compareOn"), secs=5), ed().get("compareOn"))
    # 7. Save copy: the copy has the Detail baked in
    names = lambda: {f["name"]: f["id"] for f in api.call("GET", "api/files").get("files", []) if f.get("folder") == folder}
    n0 = names(); S.click_text("photo_edit:copy"); S.wait_for(lambda: ed().get("ask") == "copy", secs=5); S.click_text("Save copy")
    rec("Save copy makes a file", S.wait_for(lambda: len(names()) == len(n0) + 1, secs=60), names())
    new = [i for n, i in names().items() if n not in n0]
    if new:
        diff = region_mean_diff(photo, api.call("GET", f"api/files/{new[0]}/raw", raw=True))
        rec("the copy differs from the original in the middle (Detail baked in)", 1.0 < diff < 999, diff)
    # 8. Smoke
    S.wait_for(lambda: not ed().get("ask"), secs=10)
    p = tg().get("photo_edit:panel")
    if p: S._at(p[0], p[1]); S.pg.mouse.wheel(0, 600); time.sleep(1)
    rec("smoke: wheel over the panel leaves the editor open", ed().get("open"), ed().get("open"))
    S.click_text("photo_edit:picture"); S.key("l"); S.key("d")
    rec("smoke: keys typed into the editor switch tools", S.wait_for(lambda: (ed().get("panel") or {}).get("current") == "detail", secs=5), ed().get("panel"))
    print(f"LOOK: {tag}-c98d-100 vs v2-4, {tag}-c98d-fit vs v2-8", flush=True)
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
