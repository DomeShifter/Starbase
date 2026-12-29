#!/usr/bin/env python3
"""Card 349 real input: a sign-in page that something before the server answers with 200 is never taken for a save, in Photos and Drive.
(Docs, Slides and Sheets: card418, card417 and card667, cases login*.) Each case saves, is told that nothing was saved and why, and then
saves for real once the server answers again.
  edits  : Photos' editor, Save (Ctrl+S)
  export : Photos' editor, Save a copy
  info   : a title typed in the Info panel
  upload : Drive > Version history > Upload new version
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import base64, json, os, re, secrets, sys, time, traceback
from pathlib import Path

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, context_menu, drive_search  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
CASES = ["edits", "export", "info", "upload"]
FOREIGN = "something other than Starbase answered. Sign in on the home screen in another tab"
# As in photos_editor_savecopy_input.py: 96 x 64, one colour.
JPEG = base64.b64decode("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAoHBwgHBgoICAgLCgoLDhgQDg0NDh0VFhEYIx8lJCIfIiEmKzcvJik0KSEiMEExNDk7Pj4+JS5ESUM8SDc9Pjv/2wBDAQoLCw4NDhwQEBw7KCIoOzs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozs7Ozv/wAARCABAAGADASIAAhEBAxEB/8QAFgABAQEAAAAAAAAAAAAAAAAAAAMG/8QAFRABAQAAAAAAAAAAAAAAAAAAABL/xAAXAQEBAQEAAAAAAAAAAAAAAAAABQYH/8QAFREBAQAAAAAAAAAAAAAAAAAAABT/2gAMAwEAAhEDEQA/AMpRSVFJszrFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCVFJUU0UyDQrRSVFExQrRSVFExQrRSVFExQrRSVFExQrRSVFExQlRSdFNHMg0KUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUKUUnRRMUJUUlRTRzINCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFCtFJUUTFD/9k=")


class Page:
    """Requests that match `at` (method, address) are answered with a sign-in page while it is set."""

    def __init__(self, s):
        self.s, self.at, self.met = s, None, 0
        s.pg.route("**/api/**", self.meet)

    def meet(self, route):
        r = route.request
        if self.at and r.method == self.at[0] and re.search(self.at[1], r.url.split("?")[0]):
            self.met += 1
            return route.fulfill(status=200, body="<html>Sign in</html>", headers={"content-type": "text/html"})
        return route.continue_()


def ask(s, method, path, **kw):
    r = s.ctx.request.fetch(s.base + path, method=method, **kw)
    s.need(r.status < 300, f"{method} {path.split('?')[0]}", (r.status, r.text()[:200]))
    return r


def photos(s, res, case):
    stem = "c349-" + secrets.token_hex(4)
    with s.setup():
        folder = ask(s, "POST", f"/api/folders?name={stem}&path=ada").json()["path"]
        pic = ask(s, "POST", f"/api/files?folder={folder}&name={stem}.jpg&as_is=1", data=JPEG).json()["id"]
        ask(s, "POST", f"/api/photos/enable?folder={folder}")
        rows = lambda: ask(s, "GET", f"/api/photos?folder={folder}&sub=1").json().get("photos", [])  # noqa: E731
        s.need(s.wait_for(lambda: rows() and all(p["state"] != "pending" for p in rows()), 60, 1), "the picture is read")
        p = Page(s)
        s.open("drive")
        s.hook("home:photos", on=True)
        s.pg.wait_for_timeout(2000)
        s.hook("home:photos:folder", path=folder)  # the tab Photos would list every picture ada has
        state = lambda: s.snapshot("home.photos") or {}  # noqa: E731
        s.need(s.wait_for(lambda: state().get("count") == 1, 30), "the picture is listed", state().get("count"))
        s.hook("home:photos:open", index=0)
        s.need(s.wait_for(lambda: state().get("viewer"), 20), "the picture is open")
        s.pg.wait_for_timeout(2000)
    ed = lambda: state().get("photo_edit") or {}  # noqa: E731
    of = lambda what: ask(s, "GET", f"/api/photos/{what}/{pic}").json()  # noqa: E731
    if case == "info":
        with s.setup():
            if "viewer:info-panel" not in (s.snapshot("targets") or {}):
                s.click_text("viewer:info")
            s.need(s.wait_for(lambda: "viewer:info:field:title" in (s.snapshot("targets") or {}), 20), "the title box is there")
        before = of("info")
        toast = lambda: str((state().get("viewer") or {}).get("toast") or "")  # noqa: E731

        def save(word):
            s.click_text("viewer:info:field:title")
            s.pg.keyboard.press("Control+a")
            s.pg.keyboard.type(word, delay=40)
            s.pg.keyboard.press("Enter")
        p.at = ("PUT", r"/api/photos/info/")
        save("Pageword")
        res["the page answered"] = bool(s.wait_for(lambda: p.met, 15, 0.1))
        res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: f"The details couldn't be saved: {FOREIGN}" in toast(), 8, 0.1))
        print("  told:", toast(), flush=True)
        s.shot("info-told")
        res["nothing on the server"] = of("info") == before
        p.at = None
        s.pg.wait_for_timeout(1500)
        save("Realword")
        res["then it is saved"] = bool(s.wait_for(lambda: "Realword" in json.dumps(of("info")), 20))
        return
    with s.setup():
        s.key("e", settle=2)
        s.need(s.wait_for(lambda: ed().get("open") is True and ed().get("loaded") and ed().get("writable") and ed().get("source"), 30), "the editor has the picture and its stored edits", ed())
        s.hook("home:photos:edit:slider", key="contrast", value=30)
        s.need(s.wait_for(lambda: ed().get("dirty") and (ed().get("edits") or {}).get("contrast") == 30, 10), "the change is there", ed())
    before = of("edits")

    def save():
        if case == "edits":
            return s.key("ctrl+s", settle=1)
        s.key("ctrl+shift+s", settle=1.5)
        s.click_text("Save copy")
    p.at = ("PUT", r"/api/photos/edits/") if case == "edits" else ("POST", r"/api/photos/export/")
    save()
    res["the page answered"] = bool(s.wait_for(lambda: p.met, 20, 0.2))
    want = ("Not saved: " if case == "edits" else "No copy made: ") + FOREIGN
    res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: want in str(ed().get("error")), 8, 0.2))
    print("  told:", ed().get("error"), "/", ed().get("message"), flush=True)
    s.shot(f"{case}-told")
    res["the editor stays, with the change"] = ed().get("open") is True and (ed().get("edits") or {}).get("contrast") == 30 and "Saved" not in str(ed().get("message"))
    res["nothing on the server"] = of("edits") == before and len(rows()) == 1
    p.at = None
    save()
    if case == "edits":
        res["then it is saved"] = bool(s.wait_for(lambda: (of("edits").get("edits") or {}).get("contrast") == 30, 20))
    else:
        res["then there is a copy"] = bool(s.wait_for(lambda: len(rows()) == 2, 30)) and bool(s.wait_for(lambda: "Saved a copy" in str(ed().get("message")), 10))


def upload(s, res, _):
    stem, old, new = "c349-" + secrets.token_hex(4), b"the old words\n", b"the new words, picked from the disk\n"
    with s.setup():
        fid = ask(s, "POST", f"/api/files?folder=ada&name={stem}.txt&as_is=1", data=old).json()["id"]
        body = lambda: ask(s, "GET", f"/api/files/{fid}").body()  # noqa: E731
        p = Page(s)
        s.open("drive")
        s.pg.wait_for_timeout(2000)
        drive_search(s, stem)
        context_menu(s.pg, f"{stem}.txt", "Version history")
        s.need(s.wait_for(lambda: "history:upload" in (s.snapshot("targets") or {}), 20), "Version history is open")
        picked = Path(f"/tmp/{stem}.txt")
        picked.write_bytes(new)
    try:
        p.at = ("PUT", r"/api/files/[0-9a-f]+$")
        s.upload(str(picked), target="history:upload", expect_request=f"api/files/{fid}")
        res["the page answered"] = bool(s.wait_for(lambda: p.met, 10, 0.1))
        said = lambda: str(s.snapshot("home.error") or "")  # noqa: E731
        res["says that it isn't saved, and why"] = bool(s.wait_for(lambda: f"Not saved: {FOREIGN}" in said(), 10, 0.1))
        print("  told:", said(), flush=True)
        s.shot("upload-told")
        res["the file is the same"] = body() == old
        p.at = None
        s.upload(str(picked), target="history:upload", expect_request=f"api/files/{fid}")
        res["then it is saved"] = bool(s.wait_for(lambda: body() == new, 20))
    finally:
        picked.unlink()


def main():
    pos = [x for x in sys.argv[1:] if not x.startswith("--")]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots") as s:
                with s.setup():
                    s.sign_in("ada")
                (upload if case == "upload" else photos)(s, res, case)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
        time.sleep(1)
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
