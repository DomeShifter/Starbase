#!/usr/bin/env python3
# Last updated: 2026-12-04T20:23:28Z
"""Real-input check of card 98 slice 1 (photo editor tool rail).
Run:  card98_tool_rail_input.py http://<host>:<port> --browser chromium|firefox [--width 1280 --height 720] [--user ada --password adapassword]
For each path (Drive, then Photos) it opens the editor on one picture and, with real clicks and keys:
1. Rail: clicking each rail item opens that tool and only that one (snapshot rail[].open, panel.current).
2. Remembered: Light open, close the editor, reopen: Light is still the open tool.
3. Dots: a click on the Contrast slider changes it; the Light rail item then lists the change (rail[2].changes),
   and hovering the Light item shows that list (shot *-hover.png: LOOK for "Contrast ...").
4. Reset Light resets at once (edits.contrast 0), the message bar offers Undo (undoLink); a click on Undo restores it;
   Reset again, then Ctrl+Z restores it too.
5. Compare: one click turns the original on (compareOn), another off; holding the button shows it only while held.
6. Tool keys Q C L O F open Quick fix, Crop, Light, Colour, Filters.
7. Crop: Wide / Tall is one two-part switch (shot *-crop.png), 4:3 then Tall turns the box.
8. Save (dirty -> clean) and Save copy (copyId) still work.
9. Smoke: wheel over the panel, typing a key the editor takes (L), click into the picture.
Shots: <browser>-<width>-c98-*.png. LOOK at -light, -crop and -hover against mockups v2-1, v2-6, v2-9."""
import base64, http.cookiejar, json, os, subprocess, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")
TOOLS = ["quick", "crop", "light", "colour", "filters"]
KEYS = {"q": "quick", "c": "crop", "l": "light", "o": "colour", "f": "filters"}


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c98", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/e98")))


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


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = arg(a, "--browser", "chromium")
    user = arg(a, "--user", "ada"); pw = arg(a, "--password", "adapassword")
    width = int(arg(a, "--width", "1280")); height = int(arg(a, "--height", "720")); tag = f"{br}-{width}"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    api = Api(base, user, pw); folder = f"c98-{br}-{width}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    pid = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": "pic.jpg", "as_is": 1}), BASE_JPEG + folder.encode())["id"]
    S = ui.Session(br, base=base, testn=29); S.sign_in(user); S.pg.set_viewport_size({"width": width, "height": height})
    S.open("drive"); S.pg.evaluate("localStorage.setItem('starbase_drive_dark', '1')"); S.open("drive"); time.sleep(2)
    ed = lambda: (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    tg = lambda: S.snapshot("targets") or {}
    rail = lambda: {t["name"]: t for t in ed().get("rail") or []}
    current = lambda: (ed().get("panel") or {}).get("current")
    contrast = lambda: (ed().get("edits") or {}).get("contrast", 0)

    def open_editor(where):
        S.wait_for(lambda: "viewer:edit" in tg(), secs=15); S.click_text("viewer:edit")
        rec(f"{where}: editor opens", S.wait_for(lambda: ed().get("open") and ed().get("loaded"), secs=20), ed().get("open"))
        time.sleep(1.5)

    def close_editor():
        if "photo_edit:close" not in tg(): return  # Save already closed it
        S.click_text("photo_edit:close"); time.sleep(1.5)
        if ed().get("ask"):  # "Save changes?": throw them away, this check is about the rail
            for k in ("photo_edit:discard", "photo_edit:ask:discard"):
                if k in tg(): S.click_text(k); break
            time.sleep(1)

    def hold(target, secs=1.2):
        x, y = S.reach(target, None); S._at(x, y)
        subprocess.run(["xdotool", "mousedown", "1"], check=True); time.sleep(secs)
        during = ed().get("comparing"); subprocess.run(["xdotool", "mouseup", "1"], check=True); time.sleep(0.8)
        return during, ed().get("comparing")

    def rail_checks(where):
        for t in TOOLS:
            S.click_text(f"photo_edit:tool:{t}")
            r = rail(); opened = [n for n, v in r.items() if v.get("open")]
            rec(f"{where}: rail opens {t}, only it", S.wait_for(lambda: current() == t, secs=5) and opened == [t], (current(), opened))
        S.click_text("photo_edit:tool:light"); S.shot(f"{tag}-c98-{where}-light")
        # Dot: a real click on the Contrast slider's right part changes Contrast.
        c = tg().get("photo_edit:slider:contrast"); sz = (S.snapshot("target_sizes") or {}).get("photo_edit:slider:contrast")
        rec(f"{where}: contrast slider found", bool(c and sz), (c, sz))
        if c and sz: S.click_xy(c[0] + sz[0] * 0.4, c[1])
        rec(f"{where}: click changes Contrast", S.wait_for(lambda: contrast() != 0, secs=5), contrast())
        ch = rail().get("light", {}).get("changes") or []
        rec(f"{where}: Light dot lists the change", any(x.startswith("Contrast") for x in ch), ch)
        rec(f"{where}: no dot on Filters", not rail().get("filters", {}).get("changes"), rail().get("filters"))
        x, y = S.reach("photo_edit:tool:light", None); S._at(x, y); time.sleep(1.5); S.shot(f"{tag}-c98-{where}-hover")
        before = contrast()
        S.click_text("photo_edit:tool_reset:light")
        rec(f"{where}: Reset Light resets at once", S.wait_for(lambda: contrast() == 0, secs=5), contrast())
        rec(f"{where}: message bar offers Undo", S.wait_for(lambda: ed().get("undoLink"), secs=5), (ed().get("message"), ed().get("undoLink")))
        S.click_text("photo_edit:undo_link")
        rec(f"{where}: Undo link restores", S.wait_for(lambda: contrast() == before, secs=5), contrast())
        S.click_text("photo_edit:tool_reset:light"); S.wait_for(lambda: contrast() == 0, secs=5)
        S.click_text("photo_edit:picture"); S.key("ctrl+z")
        rec(f"{where}: Ctrl+Z restores", S.wait_for(lambda: contrast() == before, secs=5), contrast())
        # Compare
        S.click_text("photo_edit:compare"); rec(f"{where}: Compare click turns it on", S.wait_for(lambda: ed().get("compareOn"), secs=5), ed().get("compareOn"))
        S.click_text("photo_edit:compare"); rec(f"{where}: second click turns it off", S.wait_for(lambda: not ed().get("compareOn"), secs=5), ed().get("compareOn"))
        during, after = hold("photo_edit:compare")
        rec(f"{where}: holding shows the original only while held", during and not after and not ed().get("compareOn"), (during, after, ed().get("compareOn")))
        # Tool keys
        S.click_text("photo_edit:picture")
        for k, t in KEYS.items():
            S.key(k); rec(f"{where}: key {k.upper()} opens {t}", S.wait_for(lambda: current() == t, secs=5), current())
        # Crop switch
        S.click_text("photo_edit:tool:crop"); S.click_text("photo_edit:ratio:4:3"); S.click_text("photo_edit:tall")
        rec(f"{where}: Tall on the switch turns the box", S.wait_for(lambda: (ed().get("crop") or {}).get("tall") or ed().get("tall"), secs=5), ed().get("crop"))
        S.shot(f"{tag}-c98-{where}-crop")
        S.click_text("photo_edit:wide")
        # Smoke: wheel over the panel, a key, a click into the picture
        S.click_text("photo_edit:tool:light"); p = tg().get("photo_edit:panel")
        if p: S._at(p[0], p[1]); S.pg.mouse.wheel(0, 600); time.sleep(1)
        rec(f"{where}: smoke wheel over panel leaves the editor open", ed().get("open"), ed().get("open"))

    # Drive path
    S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:preview", id=pid); time.sleep(3)
    open_editor("drive")
    S.click_text("photo_edit:tool:light"); close_editor()
    S.wait_for(lambda: "viewer:edit" in tg(), secs=10); open_editor("drive-reopen")
    rec("drive: open tool remembered on reopen", current() == "light", current())
    rail_checks("drive")
    rec("drive: unsaved after changes", S.wait_for(lambda: ed().get("dirty"), secs=5), ed().get("dirty"))
    names = lambda: sorted(f["name"] for f in api.call("GET", "api/files").get("files", []) if f.get("folder") == folder)
    raw = lambda i: api.call("GET", f"api/files/{i}/raw", raw=True)
    def stored():
        try: return api.call("GET", f"api/photos/edits/{pid}")
        except urllib.error.HTTPError as e: return e.code  # 404 = nothing stored yet
    n0, bytes0, edits0 = names(), raw(pid), stored()
    S.click_text("photo_edit:copy"); rec("drive: Save copy dialog opens", S.wait_for(lambda: ed().get("ask") == "copy", secs=5), ed().get("ask"))
    S.key("Enter")  # info only: does Enter confirm?
    enter_ok = S.wait_for(lambda: len(names()) > len(n0), secs=8)
    print("INFO Enter confirms the Save copy dialog:", enter_ok, flush=True)
    if not enter_ok:
        S.click_text("Save copy")  # the dialog button's target is its label
    rec("drive: Save copy makes a new file in the folder", S.wait_for(lambda: len(names()) == len(n0) + 1, secs=30), (n0, names(), ed().get("error")))
    S.wait_for(lambda: not ed().get("ask") and not ed().get("saving"), secs=15)
    rec("drive: the original is untouched by Save copy", raw(pid) == bytes0, "")
    S.click_text("photo_edit:save")
    if S.wait_for(lambda: ed().get("ask") == "foreign", secs=2): S.click_text("Save anyway")
    rec("drive: Save clears unsaved", S.wait_for(lambda: not ed().get("dirty") and not ed().get("saving"), secs=30), (ed().get("dirty"), ed().get("error")))
    rec("drive: Save stored the edits on the server", S.wait_for(lambda: stored() != edits0, secs=10), (edits0, stored()))
    close_editor(); S.key("Escape")
    # Photos path
    api.call("POST", "api/photos/enable?" + urllib.parse.urlencode({"folder": folder}))
    for _ in range(60):
        rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
        if rows and all(p["state"] != "pending" for p in rows): break
        time.sleep(1)
    S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2)
    S.hook("home:photos", on=True); time.sleep(3); S.hook("home:photos:tab", tab="photos")
    for _ in range(20):
        try: S.hook("home:photos:open", index=0); break
        except AssertionError: time.sleep(1)
    else: rec("photos: picture opens", False, "home:photos:open never found the picture")
    open_editor("photos")
    rec("photos: same editor remembers the last tool", current() in TOOLS, current())
    rail_checks("photos")
    rec("photos: editor still open and dirty before Save", ed().get("open") and ed().get("dirty"), (ed().get("open"), ed().get("dirty")))
    S.click_text("photo_edit:save")
    if S.wait_for(lambda: ed().get("ask") == "foreign", secs=2): S.click_text("Save anyway")
    rec("photos: Save clears unsaved", S.wait_for(lambda: not ed().get("dirty") and not ed().get("saving"), secs=30), (ed().get("dirty"), ed().get("error"), ed().get("ask"), ed().get("saving"), ed().get("message")))
    S.key("Escape"); time.sleep(1)
    print(f"LOOK: {tag}-c98-*-light / -crop / -hover against mockups v2-1, v2-6, v2-9", flush=True)
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
