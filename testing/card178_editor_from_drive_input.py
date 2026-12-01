#!/usr/bin/env python3
# Last updated: 2026-12-01T16:43:00Z
"""Real-input check of card 178 (one photo editor, readable from Drive). Not yet run by the build helper.
Run:  card178_editor_from_drive_input.py http://<host>:<port> --browser chromium|firefox [--user ada --password adapassword]
1. Drive in its LIGHT look (localStorage starbase_drive_dark=0), a folder with one picture, Photos NOT on for it.
2. Opens the picture from Drive (as a double-click does), presses E (Edit): the editor must wear the dark look
   (test hook photo_edit.colours.dark, every area dark, text light) and stay so; shot of the Adjust panel.
3. Closes the editor (Escape) and the viewer: Drive is light again (colours.dark false).
4. Same picture through Photos (Photos on, Photos tab, open, E): the same colours, and a shot of the same panel
   crop. LOOK at both crops side by side: slider names (Brightness, Contrast...), QUICK FIXES buttons, dark
   histogram and dark scrollbar, identical in both."""
import base64, http.cookiejar, json, os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c178", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/e178")))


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


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"; pw = a[a.index("--password") + 1] if "--password" in a else "adapassword"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    api = Api(base, user, pw); folder = f"c178-{br}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    pid = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": "pic.jpg", "as_is": 1}), BASE_JPEG + folder.encode())["id"]
    for i in range(45):  # enough rows that the Drive list scrolls (smoke check)
        api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": f"f{i:02d}.txt", "as_is": 1}), b"x")
    width = int(a[a.index("--width") + 1]) if "--width" in a else 1280; br_tag = f"{br}-{width}"
    S = ui.Session(br, base=base); S.sign_in(user); S.pg.set_viewport_size({"width": width, "height": 800})
    S.open("drive"); S.pg.evaluate("localStorage.setItem('starbase_drive_dark', '0')"); S.open("drive"); time.sleep(2)
    ed = lambda: (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    light = lambda h: max(int(h[i:i + 2], 16) for i in (1, 3, 5)) >= 0x40
    def dark_ok(c): return bool(c) and c.get("dark") and not any(light(c[k]) for k in ("page", "bars", "stage", "panel")) and light(c["text"])
    def panel_shot(name):
        snap = S.snapshot()
        c = (snap.get("targets") or {}).get("photo_edit:panel"); sz = (snap.get("target_sizes") or {}).get("photo_edit:panel")
        rec(f"{name}: panel target", bool(c and sz), (c, sz))
        S.shot(name)
        if c and sz:  # targets are centres, target_sizes [w, h] (CSS px)
            w, h = sz[0], sz[1]
            S.pg.screenshot(path=os.path.join(S.outdir, f"{name}-panel.png"), clip={"x": c[0] - w / 2, "y": c[1] - h / 2, "width": w, "height": h})
    # Drive path
    S.hook("home:folder", path=folder); time.sleep(2)
    rec("Drive starts light", (S.snapshot("home.photos") or {}).get("photo_edit", {}).get("colours", {}).get("dark") in (False, None))
    S.hook("home:preview", id=pid); time.sleep(3)
    S.wait_for(lambda: "viewer:edit" in (S.snapshot("targets") or {}), secs=15)
    S.click_text("viewer:edit")  # the pencil, a real click (a key press may miss Firefox's focus)
    S.wait_for(lambda: ed().get("open"), secs=10); time.sleep(2)
    c_drive = ed().get("colours")
    rec("from Drive: editor open", ed().get("open") is True, ed())
    rec("from Drive: editor is dark with light text", dark_ok(c_drive), c_drive)
    S.pg.mouse.wheel(0, 400); time.sleep(1)  # scroll the panel: still dark
    panel_shot(f"{br_tag}-c178-drive-editor")
    S.click_text("photo_edit:close"); time.sleep(1.5)
    S.wait_for(lambda: "viewer:back" in (S.snapshot("targets") or {}), secs=10); S.click_text("viewer:back"); time.sleep(2)
    rec("closed: Drive is light again", not (ed().get("colours") or {}).get("dark"), ed())
    S.shot(f"{br_tag}-c178-drive-after")
    # Smoke (card 109): after the editor closed, Drive's main content still takes a click, the wheel and typing.
    tg = lambda: S.snapshot("targets") or {}; hs = lambda: S.snapshot("home") or {}
    it = tg().get("item:f03.txt")
    rec("smoke: list row found", bool(it), sorted(k for k in tg() if k.startswith("item:"))[:5])
    if it:
        S.click_text("item:f03.txt")
        rec("smoke: click selects a row", S.wait_for(lambda: hs().get("selected") == 1, secs=10), hs().get("selected"))
        y0 = it[1]; S.pg.mouse.move(it[0] + 40, y0 + 10); S.pg.mouse.wheel(0, 1500); time.sleep(1.2)
        y1 = (tg().get("item:f03.txt") or [0, None])[1]
        rec("smoke: wheel scrolls the list", y1 != y0, (y0, y1))
    S.click_text("drive:search"); S.pg.keyboard.type("f1", delay=30)
    rec("smoke: typing reaches the search box", S.wait_for(lambda: hs().get("search") not in (None, "", {}), secs=10), hs().get("search"))
    S.key("Escape"); time.sleep(1)
    # Photos path
    api.call("POST", "api/photos/enable?" + urllib.parse.urlencode({"folder": folder}))
    for _ in range(60):
        rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
        if rows and all(p["state"] != "pending" for p in rows): break
        time.sleep(1)
    S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2)  # reload: the app reads the new Photos folder
    S.hook("home:photos", on=True); time.sleep(3); S.hook("home:photos:tab", tab="photos")
    for _ in range(20):  # the Photos list loads asynchronously: retry until the picture is there
        try: S.hook("home:photos:open", index=0); break
        except AssertionError: time.sleep(1)
    else: rec("from Photos: picture opens", False, "home:photos:open never found the picture")
    S.wait_for(lambda: "viewer:edit" in (S.snapshot("targets") or {}), secs=15); S.click_text("viewer:edit"); S.wait_for(lambda: ed().get("open"), secs=10); time.sleep(2)
    c_photos = ed().get("colours")
    rec("from Photos: editor is dark", dark_ok(c_photos), c_photos)
    rec("same colours from Drive and Photos", c_drive == c_photos, (c_drive, c_photos))
    S.pg.mouse.wheel(0, 400); time.sleep(1)
    panel_shot(f"{br_tag}-c178-photos-editor")
    S.key("Escape"); time.sleep(1)
    print("LOOK: compare *-c178-drive-editor-panel.png with *-c178-photos-editor-panel.png (must match)", flush=True)
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
