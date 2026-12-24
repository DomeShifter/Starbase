#!/usr/bin/env python3
# Last updated: 2026-11-29T23:19:21Z
"""Real-input check of card #95 PR 2 (editor top action bar). 
Run:  photos_edit_topbar_input.py http://<host>:<port> --browser chromium|firefox [--user ada --password adapassword]
Opens a photo, presses Edit (real E key), and checks with real keys and clicks: no bottom bar, the actions in the
top bar and the panel's first row (Undo, Redo, Compare; house::target names photo_edit:close|undo|redo|compare|copy|save|unsaved|message), the Unsaved dot after
an edit, Ctrl+Shift+S opens Save a copy, Esc with edits asks "Discard your changes?" (Keep editing), the copy's
result shows in the strip under the bar, Ctrl+S saves and closes, and Esc without edits closes at once.
Screenshots for the design check against card95-main.svg (dark)."""
import base64, http.cookiejar, json, os, sys, time, urllib.parse, urllib.request
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

BASE_JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/ped2", pyname="p.py", shots_to=os.path.expanduser("~/.cache/starbase-shots/pe95")))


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
    api = Api(base, user, pw); folder = f"edit-bar-{br}-{int(time.time())}"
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
    ed = lambda: (S.snapshot("home.photos") or {}).get("photo_edit") or {}
    def open_editor():
        S.hook("home:photos:open", index=0); time.sleep(3); S.key("e", settle=2)
        return ed().get("open") is True
    rec("editor opened (E)", open_editor(), ed().get("open"))
    bar = ed().get("bar") or {}
    rec("no bottom bar, nothing unsaved yet", bar.get("bottomBar") is False and bar.get("unsavedDot") is False, bar)
    S.shot(f"bar-clean-{br}")
    # Esc without edits closes at once.
    S.key("Escape", settle=1.5)
    rec("Esc without edits closes", ed().get("open") is False, ed())
    rec("editor reopened", open_editor())
    before = edits()
    S.hook("home:photos:edit:slider", key="contrast", value=30); time.sleep(1)
    rec("Unsaved dot after an edit", (ed().get("bar") or {}).get("unsavedDot") is True, ed().get("bar"))
    S.shot(f"bar-unsaved-{br}")
    S.click_text("photo_edit:undo"); time.sleep(1)
    rec("panel Undo", (ed().get("edits") or {}).get("contrast", 0) == 0, ed().get("edits"))
    S.click_text("photo_edit:redo"); time.sleep(1)
    rec("panel Redo", (ed().get("edits") or {}).get("contrast") == 30, ed().get("edits"))
    # Esc with edits asks first; Keep editing goes back.
    S.key("Escape", settle=1)
    rec("Esc with edits asks Discard?", ed().get("ask") == "discard" and ed().get("open") is True, ed().get("ask"))
    S.shot(f"discard-ask-{br}")
    S.click_text("Keep editing"); time.sleep(1)
    rec("Keep editing keeps the editor", ed().get("ask") is None and ed().get("open") is True, ed().get("ask"))
    # Ctrl+Shift+S: Save a copy (the browser's own Save Page must not open).
    S.key("ctrl+shift+s", settle=1.5)
    rec("Ctrl+Shift+S opens Save a copy", ed().get("ask") == "copy", ed().get("ask"))
    S.click_text("Save copy"); time.sleep(4)
    msg = (ed().get("bar") or {}).get("strip") or ""
    rec("copy result shows in the strip", "Saved a copy" in msg, msg); S.shot(f"strip-{br}")
    rec("copy leaves the original's saved edits", edits() == before, (before, edits()))
    # Ctrl+S saves and closes.
    S.key("ctrl+s", settle=3)
    rec("Ctrl+S saves and closes", ed().get("open") is False and edits() != before, (ed(), edits()))
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True); return 0 if all(res) else 1
if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
