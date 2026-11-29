#!/usr/bin/env python3
# Last updated: 2026-11-29T22:15:01Z
"""Real-input check of card #95 PR 1 (dark photo editor). Not yet run by the build helper.
Run:  photos_edit_dark_input.py http://<host>:<port> --browser chromium|firefox [--user ada --password adapassword]
Opens a photo in the viewer, presses Edit, and checks: the editor's colours (test hook `photo_edit.colours`)
are the dark tokens from the very first frame (no white flash), a slider edit is unsaved, Save a copy makes a
copy and leaves the original's saved edits (GET api/photos/edits/<id>) unchanged, then Save keeps them.
Screenshot of the open editor for the design check against card95-main.svg."""
import base64, http.cookiejar, json, os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/ped", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/ped")))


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
    api = Api(base, user, pw); folder = f"edit-dark-{br}-{int(time.time())}"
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
    S.hook("home:photos:tab", tab="photos"); S.hook("home:photos:open", index=0); time.sleep(3)
    ed = lambda: (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    S.key("e", settle=0)  # real key: the viewer's Edit shortcut
    first = None
    for _ in range(40):  # sample from the first frames: the colours must be dark before the picture loads
        e = ed()
        if e.get("open"): first = first or e.get("colours"); break
        time.sleep(0.05)
    light = lambda h: max(int(h[i:i + 2], 16) for i in (1, 3, 5)) >= 0x40
    rec("editor opened", bool(first), first)
    rec("first frame dark (no white flash)", bool(first) and first.get("dark") and not any(light(first[k]) for k in ("page", "bars", "stage", "panel")), first)
    time.sleep(2); S.shot(f"editor-{br}")
    before = edits()
    S.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
    rec("slider edit is unsaved", ed().get("unsaved") is True, ed().get("edits"))
    S.click_text("photo_edit:copy"); time.sleep(1)
    rec("Save a copy dialog open", ed().get("ask") == "copy", ed().get("ask")); S.shot(f"copy-dialog-{br}")
    S.click_text("Save copy"); time.sleep(4)
    rec("copy made", ed().get("copied") is True and "Saved a copy" in (ed().get("message") or ""), ed().get("message"))
    rec("original's saved edits unchanged by the copy", edits() == before, (before, edits()))
    S.click_text("photo_edit:save"); time.sleep(3)
    rec("Save closes the editor", ed().get("open") is False, ed())
    rec("Save keeps the edits on the original", edits() != before, edits())
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
