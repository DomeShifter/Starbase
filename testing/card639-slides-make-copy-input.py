#!/usr/bin/env python3
"""Card 639: File > Make a copy in Slides, with a real mouse and real keys.

  typed     typed and copied straight after: the word is in the copy, and the copy opens beside the page
  open      the cursor is still in a text box, or in a table cell: the words are in the copy
  viewer    bob may only look at ada's file: his copy is his own, and he can change it
  newer     somebody saves while bob looks at the file: the copy has the newest version, and he is told before he opens it
  conflict  somebody else saved first, so ada's words go into a file of their own: no copy, and she is told
  cut       what is typed can't be saved: no copy, the words stay on the page; the same row works when saving does again

  card639-slides-make-copy-input.py [--testn N] [--browser firefox] [--only typed,viewer]
Exit 0 all pass, 1 a check failed, 3 the run can't judge (the shared kit's rule).
"""
import argparse
import html
import io
import json
import os
import re
import sys
import time
import zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
J = {"content-type": "application/json"}
ROW = "item:Make a copy"
CELL = """<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB" sz="2000"/><a:t>%s</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"""
BOXES = f"""<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>TITLE</a:t></a:r></a:p></p:txBody></p:sp>\
<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="98" name="Table"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>\
<p:xfrm><a:off x="1219200" y="3429000"/><a:ext cx="9753600" cy="702000"/></p:xfrm><a:graphic>\
<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w="4876800"/><a:gridCol w="4876800"/>\
</a:tblGrid><a:tr h="702000">{CELL % "LEFT"}{CELL % "RIGHT"}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree>"""
WHERE = {"text box": (758, 282), "table cell": (562, 448)}  # their middles on the slide
failed = []


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name, "" if ok else str(detail)[:400], flush=True)
    if not ok:
        failed.append(name)
    return ok


def parts(data):
    z = zipfile.ZipFile(io.BytesIO(data))
    return {i.filename: z.read(i.filename) for i in z.infolist()}


def packed(files):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for n, d in files.items():
            z.writestr(n, d)
    return out.getvalue()


class File:
    """A new presentation of ada's with a title and a table, and the page `who` has it open in."""

    def __init__(self, s, who):
        self.s, self.cut, self.held = s, False, None
        self.ada, self.who = self.person("ada"), self.person(who)
        r = self.ada.post(f"{s.base}/api/new?kind=slides&name=plan{time.time_ns() % 10**12}&folder=&token=c{time.time_ns()}")
        s.need(r.status == 201, "a new file", r.status)
        self.fid = r.json()["id"]
        self.save(lambda xml: xml.replace("</p:spTree>", BOXES))
        if who != "ada":
            r = self.ada.post(f"{s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {who: "view"}}), headers=J)
            s.need(r.ok, f"shared with {who}", r.status)
        self.before = self.files()

    def person(self, who):
        """Requests of that person's own, whoever has the page."""
        c = self.s.pw.request.new_context()
        r = c.post(f"{self.s.base}/api/login", data=json.dumps({"username": who, "password": f"{who}{'s' if who == 'bob' else ''}password"}), headers=J)
        self.s.need(r.ok, f"{who}'s own requests", r.status)
        return c

    def save(self, change):
        """Saves the first slide changed, from somewhere else than the page."""
        url = f"{self.s.base}/api/files/{self.fid}"
        was = self.ada.get(url)
        files = parts(was.body())
        files["ppt/slides/slide1.xml"] = change(files["ppt/slides/slide1.xml"].decode()).encode()
        r = self.ada.put(url, data=packed(files), headers={"If-Match": was.headers["etag"].strip('"')})
        self.s.need(r.ok, "saved from somewhere else", r.status)

    def files(self):
        r = self.who.get(self.s.base + "/api/files").json()
        return {f["id"]: f["name"] for f in r["files"]}

    def made(self):
        """New files of this person's that aren't where a conflict put their words."""
        return [i for i, name in self.files().items() if i not in self.before and "conflict" not in name.lower()]

    def words(self, fid=None):
        r = self.who.get(f"{self.s.base}/api/files/{fid or self.fid}")
        assert r.ok, f"the file can't be read: {r.status}"
        return html.unescape(re.sub(r"<[^>]+>", "", " ".join(d.decode("utf8", "replace") for n, d in parts(r.body()).items() if n.endswith(".xml"))))

    def open(self):
        s = self.s
        s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        s.pg.route("**/api/**", self.passing)
        s.open("slides", path=f"/slides/?file={self.fid}&test")
        s.need(s.wait_for(lambda: "menu:File" in self.targets(), 40), "Slides opens the file")
        s.need("TITLE" in json.dumps(s.snapshot("shapeDump")), "the title is on the slide")
        time.sleep(3)
        self.page = s.pg

    def passing(self, route):
        """What the page sends: stopped while `cut`; its saves wait while `held` is a list."""
        if self.cut and route.request.method in ("PUT", "POST"):
            route.abort()
        elif self.held is not None and route.request.method == "PUT":
            self.held.append(route)
        else:
            route.continue_()

    def release(self):
        waiting, self.held = self.held, None
        for route in waiting:
            route.continue_()
        return len(waiting)

    def targets(self):
        return self.s.snapshot("targets") or {}

    def said(self):
        return (self.s.snapshot("bar") or {}).get("text") or ""

    def type(self, word, into="text box", leave=True):
        s = self.s
        s.pg.mouse.dblclick(*WHERE[into])
        s.need(s.wait_for(lambda: s.snapshot("editing"), 5, 0.1), f"the cursor is in the {into}")
        s.pg.keyboard.press("Control+End")
        s.pg.keyboard.type(word)
        if leave:
            s.pg.keyboard.press("Escape")

    def copy(self, meanwhile=None):
        """File > Make a copy; `meanwhile`: between the menu and the row."""
        s = self.s
        s.click_text("menu:File")
        s.wait_for(lambda: "item:Share" in self.targets(), 6, 0.1)
        at = self.targets().get(ROW)
        if not at:
            raise AssertionError("File has no Make a copy")
        if meanwhile:
            meanwhile()
        s.click_xy(*at[:2], settle=0.2)

    def tab(self, fid, secs=15):
        """The tab the copy is open in."""
        return self.s.wait_for(lambda: next((p for p in self.s.ctx.pages if f"file={fid}" in p.url), None), secs, 0.2)

    def opened(self, what):
        """The copy is made and opens, by itself or with Open when the browser blocks the tab. Gives its id."""
        s = self.s
        got = s.wait_for(self.made, 30, 0.3)
        if not check(f"{what}: one copy is made", got and len(got) == 1, [got, self.said()]):
            return None
        tab = self.tab(got[0], 6)
        if not tab:
            s.pg.bring_to_front()
            print("  the browser blocked the tab:", self.said(), flush=True)
            s.click_text("message-bar:action")
            tab = self.tab(got[0])
        check(f"{what}: it opens beside the page", tab and self.page in s.ctx.pages, [p.url for p in s.ctx.pages])
        check(f"{what}: this page still shows the first file", f"file={self.fid}" in self.page.url)
        return got[0]


def typed(s):
    with s.setup("ada's file"):
        f = File(s, "ada")
        f.open()
    word = f"last{time.time_ns() % 10**8}"
    f.type(word)
    f.copy()
    if made := f.opened("typed"):
        check("typed: the last word is in the copy", word in f.words(made))
        check("typed: and in the file", word in f.words())


def opened(s):
    for into, old in (("text box", "TITLE"), ("table cell", "LEFT")):
        with s.setup("ada's file"):
            f = File(s, "ada")
            f.open()
        word = f"open{time.time_ns() % 10**8}"
        f.type(word, into, leave=False)
        f.copy()
        if made := f.opened(f"open {into}"):
            check(f"open {into}: the words are in the copy", old + word in f.words(made).replace(" ", ""))


def viewer(s):
    with s.setup("ada's file, open for bob"):
        f = File(s, "bob")
        f.open()
    f.copy()
    if made := f.opened("viewer"):
        check("viewer: the copy has the slides", "TITLE" in f.words(made))
        # Not "ada doesn't see it": she owns this server, and its owner lists everybody's files.
        row = next(x for x in f.who.get(s.base + "/api/files").json()["files"] if x["id"] == made)
        check("viewer: it is among his own files", row["folder"].split("/")[0] == "bob", row["folder"])
        s.pg = f.tab(made)
        s.pg.bring_to_front()
        s.pg.goto(s.pg.url + "&test")  # the page tells what is on it only with this
        s.need(s.wait_for(lambda: "menu:File" in f.targets(), 40), "the copy is open")
        time.sleep(3)
        s.shot("card639c-viewer-copy")
        word = f"bobs{time.time_ns() % 10**8}"
        f.type(word)
        check("viewer: he can change it", s.wait_for(lambda: word in f.words(made), 40, 1))
        check("viewer: ada's file stays as it was", word not in f.words())


def newer(s):
    with s.setup("ada's file, open for bob"):
        f = File(s, "bob")
        f.open()
    f.copy(meanwhile=lambda: f.save(lambda xml: xml.replace("TITLE", "NEWTITLE")))
    got = s.wait_for(f.made, 30, 0.3)
    if not check("newer: one copy is made", got and len(got) == 1, [got, f.said()]):
        return
    check("newer: it has the newest version", "NEWTITLE" in f.words(got[0]))
    check("newer: he is told", s.wait_for(lambda: "newer changes than this page shows" in f.said(), 10, 0.2), f.said())
    s.shot("card639c-newer")
    check("newer: it doesn't open by itself", not f.tab(got[0], 2))
    s.click_text("message-bar:action")
    check("newer: Open opens it", f.tab(got[0]))


def conflict(s):
    with s.setup("ada's file"):
        f = File(s, "ada")
        f.open()
    word = f"mine{time.time_ns() % 10**8}"
    f.held = []  # else the page may have saved her words already, and there is no conflict

    def theirs():
        s.need(word not in f.words(), "her words aren't saved yet")
        f.save(lambda xml: xml.replace("TITLE", "THEIRS"))

    f.type(word, leave=False)
    f.copy(meanwhile=theirs)
    s.need(s.wait_for(lambda: f.held, 10, 0.1), "the page is saving her words")
    check("conflict: no copy while she waits", not f.made(), f.made())
    f.release()
    told = s.wait_for(lambda: "No copy made" in f.said(), 30, 0.2)
    s.shot("card639c-conflict")
    check("conflict: she is told that there is no copy", told and "another file" in f.said(), [f.said(), f.files()])
    time.sleep(2)
    check("conflict: nothing is copied", not f.made(), f.made())
    kept = [i for i in f.files() if i not in f.before]
    check("conflict: her words are kept in a file", any(word in f.words(i) for i in [f.fid, *kept]), kept)


def cut(s):
    with s.setup("ada's file"):
        f = File(s, "ada")
        f.open()
    f.cut = True
    word = f"kept{time.time_ns() % 10**8}"
    f.type(word)
    f.copy()
    told = s.wait_for(lambda: "No copy made" in f.said(), 30, 0.2)
    s.shot("card639c-cut")
    check("cut: she is told why", told and "sav" in f.said(), f.said())
    check("cut: no copy", not f.made())
    check("cut: the word is still on the page", word in json.dumps(s.snapshot("shapeDump")))
    f.cut = False
    s.need(s.wait_for(lambda: word in f.words(), 60, 1), "saved once it can be")
    f.copy()
    if made := f.opened("cut, then back"):
        check("cut, then back: the word is in the copy", word in f.words(made))


CASES = {"typed": typed, "open": opened, "viewer": viewer, "newer": newer, "conflict": conflict, "cut": cut}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--only", default=",".join(CASES))
    o = ap.parse_args()
    for case in o.only.split(","):
        with Session(o.browser, testn=o.testn, outdir="shots") as s:
            with s.setup("sign in"):
                s.sign_in(*(("bob", "bobspassword") if case in ("viewer", "newer") else ("ada", "adapassword")))
            try:
                CASES[case](s)
            except Exception as e:  # one case must not hide the others
                s.shot(f"card639c-{case}-FAILED")
                check(f"{case}: finished", False, repr(e))
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
