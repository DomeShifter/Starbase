#!/usr/bin/env python3
"""Card 676 real input: speaker notes are saved while they are typed, and Delete takes no slide by accident.
ada types and clicks in a real browser; bob saves through the API.
  pause : notes typed, then nothing: no click elsewhere. WANTED: in the file, and there after a reload; one undo step.
  leave : notes typed and at once the tab is closed. WANTED: the browser asks first; the title row never says saved.
  ctrls : notes typed, Ctrl+S at once. WANTED: a save within 3 s that holds them; the cursor stays in the notes.
  colleague : ada types notes while bob saves the file. WANTED: her notes are in a file of hers, his words stay his.
  twice : a shape picked on the slide, Delete twice, then held, Backspace, Ctrl+X. WANTED: the shape goes, no slide does.
  theme : a slide clicked in the list, then Edit theme, then Delete, Backspace and Ctrl+X. WANTED: every slide is still there.
  list : a slide clicked in the list, then Delete. WANTED: that slide goes, and Undo brings it back.
  history : an older version is picked while the server is slow. WANTED: Restore cannot be pressed until it is shown.
  wayback : an older version was shown, and the file is slow to come back; notes typed meanwhile. WANTED: the page says they
    are not taken, the notes box lets go when the file is there, and notes typed after a click are saved.
Run through the browser kit (SBK_BASE / SBK_BROWSER, one browser per run); args: [browser] [case,case]."""
import html, io, json, os, re, secrets, subprocess, sys, time, traceback, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
CASES = ["pause", "leave", "ctrls", "colleague", "twice", "theme", "list", "history", "wayback"]
J = {"content-type": "application/json"}
THUMB2 = (130, 315)  # slide 2 in the list


def words(b, part):
    """The words of a .pptx in ppt/<part>: "slides" or "notesSlides"."""
    z = zipfile.ZipFile(io.BytesIO(b))
    assert any(n.startswith("ppt/slides/slide") for n in z.namelist()), "no slides in the file"
    names = sorted(n for n in z.namelist() if re.fullmatch(rf"ppt/{part}/[A-Za-z]+\d+\.xml", n))
    return " | ".join(html.unescape("".join(re.findall(r"<a:t(?: [^>]*)?>([^<]*)<", z.read(n).decode()))) for n in names)


class Deck:
    def __init__(self, s, case):
        self.s, self.res, self.asked = s, {}, []
        self.stem = f"c676-{case}-{secrets.token_hex(3)}"
        r = s.ctx.request.post(f"{s.base}/api/new?kind=slides&name={self.stem}&folder=&token={self.stem}")
        s.need(r.ok, "presentation made", r.status)
        self.fid = r.json()["id"]
        r = s.ctx.request.post(f"{s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {"bob": "edit"}}), headers=J)
        s.need(r.ok, "shared with bob", r.status)
        s.pg.on("dialog", self.answer)
        self.open()
        for i in (1, 2):
            s.hook("slide.new", at=i, layout="blank")
            s.hook("slide.go", index=i)
            s.hook("insert.textBox", rect=[100, 300, 300, 40], text=f"SLIDE{i + 1}")
        s.hook("slide.go", index=1)
        s.need(s.wait_for(lambda: "SLIDE3" in self.file("slides") and self.saved(), 40), "three slides, saved")

    def answer(self, dialog):  # stay on the page
        self.asked.append(dialog.type)
        dialog.dismiss()

    def open(self):
        self.s.open("slides", path=f"/slides/?file={self.fid}&test")
        self.s.need(self.s.wait_for(lambda: self.s.snapshot("shell.serverName") and self.s.snapshot("shapeDump") is not None, 40), "opened")
        self.s.pg.wait_for_timeout(2000)

    def saved(self):
        docs = self.s.snapshot("documents") or []
        return self.s.snapshot("shell.saved") == "saved" and bool(docs) and not any(d["dirty"] for d in docs)

    def file(self, part, fid=None):
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{fid or self.fid}")
        assert r.status == 200, f"file read: {r.status}"
        return words(r.body(), part)

    def files(self):
        return [f["id"] for f in self.s.ctx.request.get(f"{self.s.base}/api/files").json()["files"] if self.stem in f["name"]]

    def slides(self):
        return self.s.snapshot("slides")

    def notes(self, text=None):
        """Clicks in the notes box under the slide, and types."""
        s = self.s
        if not s.snapshot("notes"):
            s.hook("view.notes")
            s.pg.wait_for_timeout(800)
        size = s.pg.viewport_size or {"width": s.pg.evaluate("innerWidth"), "height": s.pg.evaluate("innerHeight")}
        # Right of the middle: a passing message ("Calibri isn't installed") lies over the box there.
        s.click_xy(size["width"] * 0.85, size["height"] - 40)
        if text:
            self.type(text)

    def type(self, text):
        subprocess.run(["xdotool", "type", "--delay", "40", text], check=True)

    def shape(self):
        """A star on slide 2, picked with the mouse."""
        s = self.s
        s.hook("shape.insert", preset="star5", rect=[300, 150, 200, 200])
        s.pg.wait_for_timeout(500)
        s.need("star5" in s.snapshot("shapeDump"), "the star is on the slide")


def pause(d):
    s = d.s
    d.notes("Hello from ada")
    d.res["the title row does not say saved"] = not d.saved()
    d.res["in the file without a click elsewhere"] = bool(s.wait_for(lambda: "Hello from ada" in d.file("notesSlides"), 20))
    d.type(" and more")
    d.res["the cursor stayed: the rest is in the file too"] = bool(s.wait_for(lambda: "Hello from ada and more" in d.file("notesSlides"), 20))
    s.wait_for(d.saved, 20)
    s.shot("pause")
    d.open()
    s.hook("slide.go", index=1)
    s.pg.wait_for_timeout(500)
    s.shot("reloaded")
    d.notes("X")
    s.shot("reloaded-typed")
    def both():  # the X shows that the box held the notes: it is saved among them
        now = d.file("notesSlides")
        return "X" in now and "Hello from ada and more" in now.replace("X", "")

    d.res["there after a reload"] = bool(s.wait_for(both, 20))
    print("  notes in the file:", d.file("notesSlides"), flush=True)


def leave(d):
    s = d.s
    d.notes("Last words")
    d.res["counted as unsaved at once"] = not d.saved()
    s.pg.close(run_before_unload=True)
    end = time.time() + 4
    while time.time() < end and not d.asked and not s.pg.is_closed():
        try:
            s.pg.wait_for_timeout(200)
        except Exception:
            break
    d.res["the browser asks first"] = d.asked == ["beforeunload"] and not s.pg.is_closed()
    if not s.pg.is_closed():
        d.res["and they are saved"] = bool(s.wait_for(lambda: "Last words" in d.file("notesSlides"), 20))


def ctrls(d):
    s = d.s
    d.notes("Quick note")
    s.key("ctrl+s", settle=0)
    d.res["saved at once"] = bool(s.wait_for(lambda: "Quick note" in d.file("notesSlides"), 3, 0.2))
    d.type(" two")
    d.res["the cursor is still in the notes"] = bool(s.wait_for(lambda: "Quick note two" in d.file("notesSlides"), 20))


def colleague(d):
    s = d.s
    r = s.pw.request.new_context()
    a = r.post(s.base + "/api/login", data=json.dumps({"username": "bob", "password": "bobspassword"}), headers=J)
    s.need(a.status == 200, "bob is signed in", a.status)
    url = f"{s.base}/api/files/{d.fid}"
    d.notes("Adas draft")
    a = r.get(url)
    src, out = zipfile.ZipFile(io.BytesIO(a.body())), io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for i in src.infolist():
            z.writestr(i, src.read(i.filename).replace(b"SLIDE3", b"BOBNEW"))
    b = r.put(url, data=out.getvalue(), headers={"If-Match": a.headers["etag"]})
    s.need(b.status == 200, "bob's save went first", b.status)
    d.type(" goes on")
    want = "Adas draft goes on"
    d.res["her notes are in a file"] = bool(s.wait_for(lambda: any(want in d.file("notesSlides", f) for f in d.files()), 40))
    d.res["bob's words stay in the file"] = "BOBNEW" in d.file("slides")
    s.shot("colleague")


def twice(d):
    s = d.s
    n = d.slides()
    d.shape()
    for _ in range(2):
        s.key("Delete")
    d.res["the shape goes"] = "star5" not in s.snapshot("shapeDump")
    d.res["Delete twice: no slide goes"] = d.slides() == n
    d.shape()
    subprocess.run(["xdotool", "keydown", "Delete"], check=True)
    s.pg.wait_for_timeout(1500)
    subprocess.run(["xdotool", "keyup", "Delete"], check=True)
    s.pg.wait_for_timeout(500)
    d.res["Delete held: no slide goes"] = d.slides() == n and "star5" not in s.snapshot("shapeDump")
    for key in ("BackSpace", "ctrl+x"):
        d.shape()
        s.key(key)
        s.key(key)
        d.res[f"{key} twice: no slide goes"] = d.slides() == n and "star5" not in s.snapshot("shapeDump")


def theme(d):
    s = d.s
    n = d.slides()
    s.click_xy(*THUMB2)
    s.need(s.snapshot("current") == 1, "slide 2 is clicked")
    s.hook("view.slideMaster")
    s.pg.wait_for_timeout(800)
    s.shot("theme")
    for key in ("Delete", "BackSpace", "ctrl+x"):
        s.key(key)
    s.hook("view.normal")
    s.pg.wait_for_timeout(500)
    d.res["every slide is still there"] = d.slides() == n


def in_list(d):
    s = d.s
    n = d.slides()
    s.click_xy(*THUMB2)
    s.need(s.snapshot("current") == 1, "slide 2 is clicked")
    s.key("Delete")
    d.res["the slide goes"] = d.slides() == n - 1
    s.key("ctrl+z")
    d.res["and comes back"] = d.slides() == n


def history(d):
    s = d.s
    held = []
    with s.setup():
        s.hook("insert.textBox", rect=[100, 100, 300, 40], text="NEWEST")
        s.need(s.wait_for(lambda: "NEWEST" in d.file("slides") and d.saved(), 40), "a newer version")
        s.pg.route(re.compile(r"/versions/[^/?]+$"), lambda route: held.append(route))
        s.click_text("save-icon")
        rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
        s.need(s.wait_for(rows, 20, 0.2), "an older version in the panel")
        s.click_text(rows()[-1])
        s.need(s.wait_for(lambda: held, 10, 0.2), "the version is asked for")
    posts = []
    s.pg.on("request", lambda r: posts.append(r.url) if r.url.endswith("/restore") else None)
    at = (s.snapshot("targets") or {}).get("history:restore")
    if at:
        s.click_xy(at[0] + (at[2] / 2 if len(at) == 4 else 0), at[1] + (at[3] / 2 if len(at) == 4 else 0))
    s.pg.wait_for_timeout(1500)
    s.shot("history-waiting")
    d.res["Restore does nothing before the version is shown"] = posts == []
    for r in held:
        r.continue_()
    d.res["then it is shown"] = bool(s.wait_for(lambda: "NEWEST" not in (s.snapshot("shapeDump") or ""), 20, 0.2))
    s.click_text("history:restore")
    d.res["and restored"] = bool(s.wait_for(lambda: "NEWEST" not in d.file("slides"), 20))


def wayback(d):
    s = d.s
    held = []
    page = lambda: ((s.snapshot("shell") or {}).get("history") or {}).get("page")  # noqa: E731
    with s.setup():
        s.hook("insert.textBox", rect=[100, 100, 300, 40], text="NEWEST")
        s.need(s.wait_for(lambda: "NEWEST" in d.file("slides") and d.saved(), 40), "a newer version")
        s.click_text("save-icon")
        rows = lambda: sorted(t for t in (s.snapshot("targets") or {}) if t.startswith("history:row-") and t not in ("history:row-0", "history:row-current"))  # noqa: E731
        s.need(s.wait_for(rows, 20, 0.2), "an older version in the panel")
        s.click_text(rows()[-1])
        s.need(s.wait_for(lambda: "NEWEST" not in (s.snapshot("shapeDump") or "") and page() == "older", 20, 0.2), "the older version is shown")
        s.pg.route(re.compile(rf"/api/files/{d.fid}$"), lambda route: held.append(route) if route.request.method == "GET" else route.continue_())
        s.click_text("history:close")
        s.need(s.wait_for(lambda: held and page() == "returning", 10, 0.2), "the file is asked for")
    d.notes("TOOEARLY")
    s.pg.wait_for_timeout(300)
    s.shot("wayback-waiting")
    d.res["the page says it is not open yet"] = page() == "returning" and "isn't open yet" in json.dumps(s.snapshot("shell"), ensure_ascii=False).replace("\u2019", "'")
    s.pg.unroute(re.compile(rf"/api/files/{d.fid}$"))
    for r in held:
        r.continue_()
    s.need(s.wait_for(lambda: page() == "live", 20, 0.2), "the file is back")
    s.pg.wait_for_timeout(500)
    d.type("STRAY")
    s.pg.wait_for_timeout(1000)
    d.notes("KEPT")
    d.res["notes typed after a click are saved"] = bool(s.wait_for(lambda: "KEPT" in d.file("notesSlides"), 20))
    now = d.file("notesSlides")
    d.res["nothing typed before that went into a slide"] = "TOOEARLY" not in now and "STRAY" not in now
    print("  notes in the file:", now, flush=True)
    s.shot("wayback")


def main():
    pos = sys.argv[1:]
    br = pos[0] if pos else os.environ.get("SBK_BROWSER", "chromium")
    fails = 0
    for case in pos[1].split(",") if len(pos) > 1 else CASES:
        res = {}
        try:
            with Session(br, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                with s.setup():
                    s.sign_in("ada")
                    d = Deck(s, case)
                res = d.res
                {"pause": pause, "leave": leave, "ctrls": ctrls, "colleague": colleague, "twice": twice, "theme": theme, "list": in_list, "history": history, "wayback": wayback}[case](d)
        except Exception as e:
            traceback.print_exc()
            res["error"] = False
            print(f"  [{br}] {case}: {type(e).__name__}: {str(e)[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {case} {res}", flush=True)
        fails += not ok
    sys.exit(1 if fails else 0)


if __name__ == "__main__":
    main()
