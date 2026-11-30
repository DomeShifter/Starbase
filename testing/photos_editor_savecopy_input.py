#!/usr/bin/env python3
# Last updated: 2026-11-30T07:30:00Z
"""Real-input check of card #95 step 7 (Photos editor: Save a copy). Not run by the build helper.
Run:  photos_editor_savecopy_input.py http://<host>:<port> --browser chromium|firefox [--user ada --password adapassword]
Checks (dark): Ctrl+Shift+S opens the dialog with the new wording and the box ticked; Save copy makes a second
picture, leaves the original's saved edits as they were (nothing is PUT), the strip shows "Saved a copy as" and an
Open link (photo_edit:open_copy); a click on Open closes the editor and the viewer is on the copy; undo/redo
(Ctrl+Z, Ctrl+Shift+Z) still work in this browser."""
import base64, http.cookiejar, json, os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/ped7", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe95c")))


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
    api = Api(base, user, pw); folder = f"edit-copy-{br}-{int(time.time())}"
    folder = api.call("POST", "api/folders?" + urllib.parse.urlencode({"name": folder})).get("path") or folder
    pid = api.call("POST", "api/files?" + urllib.parse.urlencode({"folder": folder, "name": "pic.jpg", "as_is": 1}), BASE_JPEG)["id"]
    api.call("POST", "api/photos/enable?" + urllib.parse.urlencode({"folder": folder}))
    for _ in range(60):
        rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
        if rows and all(p["state"] != "pending" for p in rows): break
        time.sleep(1)
    edits = lambda: json.dumps(api.call("GET", f"api/photos/edits/{pid}").get("edits"), sort_keys=True)
    S = ui.Session(br, base=base); S.sign_in(user)
    S.open("drive"); S.hook("home:folder", path=folder); time.sleep(2); S.hook("home:photos", on=True); time.sleep(3)
    S.hook("home:photos:tab", tab="photos")
    snap = lambda: S.snapshot("home.photos") or {}
    snap_all = lambda: S.snapshot() or {}
    ed = lambda: snap().get("photo_edit") or {}
    S.hook("home:photos:open", index=0); time.sleep(3); S.key("e", settle=2)
    rec("editor opened (E)", ed().get("open") is True)
    before = edits()
    S.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
    S.key("ctrl+z", settle=1); undone = (ed().get("edits") or {}).get("contrast", 0) == 0
    S.key("ctrl+shift+z", settle=1); redone = (ed().get("edits") or {}).get("contrast") == 30
    rec("undo then redo (Ctrl+Z, Ctrl+Shift+Z)", undone and redone, ed().get("edits"))
    S.key("ctrl+shift+s", settle=1.5)
    rec("Ctrl+Shift+S opens Save a copy, location box ticked", ed().get("ask") == "copy" and ed().get("stripLocation") is True, (ed().get("ask"), ed().get("stripLocation")))
    S.shot(f"copy-dialog-{br}")  # look: "Leave out the location (where it was taken)" + grey line below it
    S.click_text("Save copy"); time.sleep(4)
    rec("strip says Saved a copy and offers Open", "Saved a copy" in str(ed().get("message")) and ed().get("openCopyLink") is True, (ed().get("message"), ed().get("openCopyLink")))
    rec("original's saved edits untouched", edits() == before, (before, edits()))
    rows = api.call("GET", "api/photos?" + urllib.parse.urlencode({"folder": folder, "sub": 1})).get("photos", [])
    rec("a second picture exists", len(rows) == 2, [r["name"] for r in rows])
    S.shot(f"copy-strip-{br}")
    tg = lambda: snap_all().get("targets") or {}

    # smoke: with the strip showing, the editor still takes real input (nothing invisible covers it)
    ty = lambda: (tg().get("photo_edit:slider:tint") or [0, 0])[1]
    y0 = ty(); S.pg.mouse.move(1100, 500); S.pg.mouse.wheel(0, 400); time.sleep(1.2)
    rec("strip showing: wheel scrolls the edit panel", ty() != y0 and ty() != 0, (y0, ty()))
    S.pg.mouse.wheel(0, -2000); time.sleep(1)
    n0 = "photo_edit:slider:contrast" in tg()
    S.click_text("photo_edit:group:light"); time.sleep(1.2); n1 = "photo_edit:slider:contrast" in tg()
    S.click_text("photo_edit:group:light"); time.sleep(1.2); n2 = "photo_edit:slider:contrast" in tg()
    rec("strip showing: a click folds and unfolds the Light group", n0 and not n1 and n2, (n0, n1, n2))
    rec("strip still showing after that input", ed().get("openCopyLink") is True)
    S.click_text("photo_edit:open_copy"); time.sleep(3)
    v = snap().get("viewer") or {}
    rec("Open closes the editor and the viewer shows the copy", ed().get("open") is False and "edited" in str(v.get("name")), (ed().get("open"), v.get("name")))
    # smoke: the viewer on the copy takes real input (wheel zooms, arrow key moves to the other picture), then the grid
    vw = lambda: snap().get("viewer") or {}
    z0 = vw().get("zoom"); S.pg.mouse.move(450, 400); S.pg.mouse.wheel(0, -600); time.sleep(1.2)
    rec("viewer: wheel changes zoom", vw().get("zoom") != z0, (z0, vw().get("zoom")))
    S.pg.mouse.wheel(0, 3000); time.sleep(1.2); S.key("0", settle=1); n0 = vw().get("name"); S.key("Left", settle=1.5); n1 = vw().get("name")
    if n1 == n0: S.key("Right", settle=1.5); n1 = vw().get("name")  # the copy may be first in the list
    rec("viewer back at normal size", vw().get("zoom") == 1.0, vw().get("zoom"))
    rec("viewer: arrow key moves to the other picture", n0 != n1 and n1, (n0, n1, vw().get("index"), vw().get("pos"), snap().get("count")))
    S.key("Escape", settle=1.5)
    rec("Escape closes the viewer, grid is back", not snap().get("viewer") and snap().get("count") == 2, snap().get("count"))
    S.pg.mouse.move(600, 400); S.pg.mouse.wheel(0, 300); time.sleep(0.8)
    S.click_text("photos:tile:0"); time.sleep(2)
    rec("grid: a real click on a tile opens the viewer", bool(vw()), vw().get("name"))
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1
if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
