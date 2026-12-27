#!/usr/bin/env python3
"""Card 679: Move to bin from inside an open file saves what was just typed before the file goes (Sheets, Docs, Slides).

  cut     what is typed can't reach the server (the rest of the server still answers): the file stays, with the reason,
          and the words are still on the page. When saving works again, the same row bins it with the words in it
  down    nothing reaches the server at all: the same
  typed   typed and binned straight after: the words are in the file that comes back from the bin
  open    (Slides) the cursor is still in a text box, or in a table cell, when Move to bin is chosen: the words are in the
          file that comes back
  asked   someone who can't bring the file back is asked first; Cancel leaves the file, Move to bin takes it

  card679-bin-saves-first-input.py [--testn N] [--browser firefox] [--only cut,typed] [--apps sheets,docs]
Real clicks and keys. Exit 0 all pass, 1 a check failed, 3 the run can't judge (the shared kit's rule).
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
APPS = {"sheets": ("sheet", "/"), "docs": ("doc", "/docs/"), "slides": ("slides", "/slides/")}
TITLE = """<p:sp><p:nvSpPr><p:cNvPr id="99" name="Title"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="1219200" y="1371600"/>\
<a:ext cx="9753600" cy="702000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr anchor="ctr"/><a:p>\
<a:pPr algn="ctr"/><a:r><a:rPr lang="en-GB" sz="4000"/><a:t>TITLE</a:t></a:r></a:p></p:txBody></p:sp>TABLE</p:spTree>"""
CELL = """<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-GB" sz="2000"/><a:t>%s</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"""
TABLE = f"""<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="98" name="Table"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>\
<p:xfrm><a:off x="1219200" y="3429000"/><a:ext cx="9753600" cy="702000"/></p:xfrm><a:graphic>\
<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblPr/><a:tblGrid><a:gridCol w="4876800"/><a:gridCol w="4876800"/>\
</a:tblGrid><a:tr h="702000">{CELL % "LEFT"}{CELL % "RIGHT"}</a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame>"""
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


class File:
    """One new file of ada's, and the page it is open in."""

    def __init__(self, s, app, folder=""):
        self.s, self.app = s, app
        self.ada = s.pw.request.new_context()  # her own requests, whoever has the page
        r = self.ada.post(f"{s.base}/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}), headers=J)
        s.need(r.ok, "ada's own requests", r.status)
        self.kind, self.path = APPS[app]
        self.cut = None  # "saves": only what is typed doesn't get through; "all": nothing does
        self.socks = []
        name = f"plan{time.time_ns() % 10**12}"
        r = self.ada.post(f"{s.base}/api/new?kind={self.kind}&name={name}&folder={folder}&token=c{time.time_ns()}")
        s.need(r.status == 201, "a new file", r.status)
        self.fid, self.name = r.json()["id"], name
        if app == "slides":  # a blank slide has no box to type in
            url = f"{s.base}/api/files/{self.fid}"
            was = self.ada.get(url)
            out = io.BytesIO()
            with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
                for n, d in parts(was.body()).items():
                    z.writestr(n, d.replace(b"</p:spTree>", TITLE.replace("TABLE", TABLE).encode()) if n == "ppt/slides/slide1.xml" else d)
            r = self.ada.put(url, data=out.getvalue(), headers={"If-Match": was.headers["etag"]})
            s.need(r.ok, "a title to type in", r.status)

    def share(self, who, role):
        r = self.ada.post(f"{self.s.base}/api/files/{self.fid}/sharing", data=json.dumps({"people": {who: role}}), headers=J)
        self.s.need(r.ok, f"shared with {who}", r.status)

    def open(self):
        s = self.s
        s.pg.close(run_before_unload=False)
        s.pg = s.ctx.new_page()
        s.pg.route("**/api/**", self.request)
        s.pg.route_web_socket("**/*", self.socket)
        s.open(self.app, path=f"{self.path}?file={self.fid}&test")
        s.need(s.wait_for(lambda: "menu:File" in self.targets(), 40), f"{self.app} opens the file")
        time.sleep(3)

    def request(self, route):
        r = route.request
        if self.cut == "all" or self.cut == "saves" and r.method in ("PUT", "POST"):
            return route.abort()
        return route.continue_()

    def socket(self, ws):
        """The line Sheets sends its changes over: the browser's own offline switch leaves it open."""
        if self.cut:
            return ws.close()
        self.socks.append(ws)
        server = ws.connect_to_server()
        ws.on_message(lambda m: None if self.cut else server.send(m))
        return None

    def break_line(self, how):
        self.cut = how
        for ws in self.socks:
            try:
                ws.close()
            except Exception:  # already closed by the page
                pass
        self.socks = []
        time.sleep(1.5)

    def targets(self):
        return self.s.snapshot("targets") or {}

    def said(self):
        """The words of the message on the page; "" when the page has gone to Drive."""
        try:
            seen = [self.s.snapshot(k) for k in ("bar", "message_bar", "message")] if self.here() else []
        except Exception:  # it goes at this moment
            return ""
        return " ".join(str(b.get("text") if isinstance(b, dict) else b) for b in seen if b)

    def type(self, word, into="text box", leave=True):
        """Types `word` and leaves it as someone does who goes straight to the menu; not `leave`: the cursor stays in it."""
        s = self.s
        if self.app == "sheets":
            s.hook("selection.set", range="B2")
            s.click_xy(*s.snapshot("activeXY"))
        elif self.app == "docs":
            s.pg.mouse.click(700, 420)
        else:
            s.pg.mouse.dblclick(*WHERE[into])
            time.sleep(0.5)
            s.pg.keyboard.press("Control+End")
        s.pg.keyboard.type(word)
        if leave and self.app != "docs":  # a cell is entered; a text box is left
            s.pg.keyboard.press("Enter" if self.app == "sheets" else "Escape")

    def bin(self):
        s = self.s
        s.click_text("menu:File")
        s.wait_for(lambda: self.row(), 6, 0.1)
        s.need(self.row(), f"File has Move to bin in {self.app}", sorted(self.targets())[:60])
        s.click_xy(*self.row()[:2], settle=0.2)

    def row(self):
        t = self.targets()
        return t.get("Move to bin") or t.get("item:Move to bin")

    def listed(self):
        r = self.ada.get(self.s.base + "/api/files")
        assert r.ok, r.status
        return any(f["id"] == self.fid for f in r.json()["files"])

    def here(self):
        return f"file={self.fid}" in self.s.pg.url

    def words(self, back=False):
        """What the file on the server says; `back` first takes it out of ada's bin."""
        api = self.ada
        if back:
            was = [b for b in api.get(f"{self.s.base}/api/bin").json() if f"/{self.name}." in b["original"]]
            self.s.need(len(was) == 1, "one of that name in the bin", was)
            r = api.post(f"{self.s.base}/api/bin/restore", params={"name": was[0]["name"], "expect": was[0]["original"], "exact": "1"})
            self.s.need(r.ok, "taken back out of the bin", r.status)
        r = api.get(f"{self.s.base}/api/files/{self.fid}")
        assert r.ok, f"the file can't be read: {r.status}"
        return html.unescape(re.sub(r"<[^>]+>", "", " ".join(d.decode("utf8", "replace") for n, d in parts(r.body()).items() if n.endswith(".xml"))))

    def on_page(self, word):
        s = self.s
        if self.app == "sheets":
            s.hook("selection.set", range="B2")
            time.sleep(0.4)
        return word in json.dumps(s.snapshot(), ensure_ascii=False)


def line(s, app, how):
    """`cut` and `down`: what was typed can't be saved."""
    with s.setup(f"{app} open"):
        f = File(s, app)
        f.open()
        if app == "slides":
            s.need("TITLE" in f.words(), "the title is there")
    word = f"kept{time.time_ns() % 10**8}"
    what = f"{app}, {how}"
    f.break_line("saves" if how == "cut" else "all")
    f.type(word)
    f.bin()
    s.wait_for(lambda: "Not moved to the bin" in f.said() or not f.here(), 60, 0.3)
    time.sleep(1)
    s.shot(f"card679-{app}-{how}")
    if not check(f"{what}: the file stays", f.listed() and f.here(), [f.listed(), s.pg.url]):
        time.sleep(3)
        if not f.listed():
            check(f"{what}: what was typed is in the file that comes back", word in f.words(back=True))
        return
    check(f"{what}: it says why", "Not moved to the bin" in f.said() and "sav" in f.said(), f.said())
    check(f"{what}: what was typed is still on the page", f.on_page(word))
    f.cut = None
    s.need(s.wait_for(lambda: word in f.words(), 60, 1), f"{what}: saved once it can be")
    f.bin()
    gone = s.wait_for(lambda: not f.listed(), 60, 0.3)
    if check(f"{what}: the same row bins it once the line is back", gone, f.said()):
        check(f"{what}: with the words in it", word in f.words(back=True))


def cut(s, app): line(s, app, "cut")
def down(s, app): line(s, app, "down")


def typed(s, app):
    with s.setup(f"{app} open"):
        f = File(s, app)
        f.open()
    word = f"last{time.time_ns() % 10**8}"
    f.type(word)
    f.bin()
    if not check(f"{app}, typed: the file goes to the bin", s.wait_for(lambda: not f.listed(), 60, 0.3), f.said()):
        return
    check(f"{app}, typed: Drive opens", s.wait_for(lambda: "file=" not in s.pg.url, 20), s.pg.url)
    check(f"{app}, typed: the last word is in the file that comes back", word in f.words(back=True))


def opened(s, app):
    """Slides: a box or a cell with the cursor still in it. Sheets' open cell and box are in its own tests."""
    for into, old in (("text box", "TITLE"), ("table cell", "LEFT")):
        with s.setup(f"{app} open"):
            f = File(s, app)
            f.open()
            s.need(old in f.words(), f"the {into} is there")
        word = f"open{time.time_ns() % 10**8}"
        f.type(word, into, leave=False)
        s.need(s.wait_for(lambda: s.snapshot("editing"), 5, 0.1), f"the cursor is in the {into}")
        s.shot(f"card679-{app}-open-{into.replace(' ', '-')}")
        f.bin()
        if check(f"{app}, open {into}: the file goes to the bin", s.wait_for(lambda: not f.listed(), 60, 0.3), f.said()):
            check(f"{app}, open {into}: the words are in the file that comes back", old + word in f.words(back=True).replace(" ", ""))


def asked(s, app):
    """s: bob. The file is ada's own, and he may edit it."""
    with s.setup("ada's file, open for bob"):
        f = File(s, app)
        f.share("bob", "edit")
        f.open()
    word = f"bobs{time.time_ns() % 10**8}"
    f.type(word)
    f.bin()
    up = s.wait_for(lambda: "tobin:ok" in f.targets(), 15, 0.2)
    s.shot(f"card679-{app}-asked")
    if not check(f"{app}, asked: he is asked first", up and f.listed(), [f.listed(), s.pg.url]):
        return
    s.click_text("tobin:cancel")
    time.sleep(1.5)
    check(f"{app}, asked: Cancel leaves the file open", f.listed() and f.here() and "tobin:ok" not in f.targets())
    f.bin()
    s.need(s.wait_for(lambda: "tobin:ok" in f.targets(), 15, 0.2), "asked again")
    s.click_text("tobin:ok")
    check(f"{app}, asked: Move to bin takes it", s.wait_for(lambda: not f.listed(), 60, 0.3), f.said())
    check(f"{app}, asked: his last word is in what ada takes back", word in f.words(back=True))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn")
    ap.add_argument("--browser")
    ap.add_argument("--only", default="cut,down,typed,open,asked")
    ap.add_argument("--apps", default="sheets,docs,slides")
    o = ap.parse_args()
    for app in o.apps.split(","):
        for case in o.only.split(","):
            if case == "open" and app != "slides":
                continue
            with Session(o.browser, testn=o.testn, outdir="shots") as s:
                with s.setup("sign in"):
                    s.sign_in(*(("bob", "bobspassword") if case == "asked" else ("ada", "adapassword")))
                try:
                    {"open": opened}.get(case, globals().get(case))(s, app)
                except Exception as e:  # one case must not hide the others
                    s.shot(f"card679-{app}-{case}-FAILED")
                    check(f"{app}, {case}: finished", False, repr(e))
    print("FAILED " + ", ".join(failed) if failed else "ALL PASS", flush=True)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
