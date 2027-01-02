#!/usr/bin/env python3
"""Card 497 real input: who may only read a document sees its open suggestions as marks and can settle none.
ada owns a file with one added and one struck word, both suggested; bob may only read it.
reader  bob opens it: Viewing, marks on, no Accept or Reject in the Comments panel, and typed letters change nothing.
history bob opens the version history and closes it again: the marks are still there.
role    bob may edit at first and has the page open; ada makes him a reader. Marks all the time, then Viewing with marks.
own     ada picks Viewing in the mode box: the text with the suggestions accepted. Editing again: the marks are back.
SBK_BASE / SBK_BROWSER come from the browser kit; arguments name the parts.
"""
import io, json, os, re, secrets, subprocess, sys, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
BY = 'w:author="Cleo" w:date="2026-03-01T10:00:00Z"'
BODY = ('<w:p><w:r><w:t xml:space="preserve">Water the </w:t></w:r>'
        f'<w:del w:id="1" {BY}><w:r><w:delText>ferns</w:delText></w:r></w:del>'
        f'<w:ins w:id="2" {BY}><w:r><w:t>mosses</w:t></w:r></w:ins>'
        '<w:r><w:t xml:space="preserve"> on Monday</w:t></w:r></w:p>')


def docx():
    head, pk = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>', "http://schemas.openxmlformats.org/package/2006"
    main = "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"
    rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    parts = {
        "[Content_Types].xml": f'{head}<Types xmlns="{pk}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
                               f'<Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{main}"/></Types>',
        "_rels/.rels": f'{head}<Relationships xmlns="{pk}/relationships"><Relationship Id="rId1" Type="{rel}" Target="word/document.xml"/></Relationships>',
        "word/document.xml": f'{head}<w:document xmlns:w="{W}"><w:body>{BODY}</w:body></w:document>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, xml in parts.items():
            z.writestr(name, xml)
    return out.getvalue()


class Doc:
    def __init__(self, s, name, role):
        self.s = s
        s.sign_in("ada")
        r = s.ctx.request.post(f"{s.base}/api/files?folder=ada&name={name}-{secrets.token_hex(3)}.docx&as_is=1", data=docx())
        assert r.status < 300, f"upload {r.status} {r.text()[:120]}"
        self.id = r.json()["id"]
        self.share(role)

    def share(self, role):
        r = self.s.ctx.request.post(f"{self.s.base}/api/files/{self.id}/sharing", headers={"content-type": "application/json"}, data=json.dumps({"people": {"bob": role}}))
        assert r.status < 400, f"sharing {r.status} {r.text()[:120]}"

    def open(self, who):
        self.s.sign_in(who)
        self.s.open("docs", path=f"/docs/?file={self.id}&test")
        assert self.s.wait_for(lambda: self.s.snapshot("shell.pageRects") and self.s.snapshot("shell.mode"), secs=60), "not opened"
        time.sleep(2)

    def marks(self):
        v = self.s.hook("view.state") or {}
        return self.s.snapshot("shell.mode"), v.get("showMarkup")

    def file(self):
        r = self.s.ctx.request.get(f"{self.s.base}/api/files/{self.id}")
        assert r.status == 200, f"download {r.status}"
        return r.body()


def reader(s, shot):
    d = Doc(s, "c497-reader", "view")
    was = d.file()
    d.open("bob")
    res = {"Viewing, with marks": bool(s.wait_for(lambda: d.marks() == ("viewing", True), secs=10))}
    shot("reader")
    s.hook("view.commentsPane", value=True)
    time.sleep(1)
    shot("reader-panel")
    rows = s.snapshot("suggestionRows") or []
    res["listed, with nothing to accept or reject"] = len(rows) == 1 and rows[0]["buttons"] is False and not s.snapshot("settleAll")
    s.hook("select.text", text="Monday")
    time.sleep(0.5)
    c = s.snapshot("caret")
    if c:
        s.click_xy(c["x"] - 4, c["y"] + c["h"] / 2)
    subprocess.run(["xdotool", "type", "--delay", "60", "xyz"], check=True)
    time.sleep(3)
    res["typing changes nothing"] = d.file() == was
    return res


def history(s, shot):
    d = Doc(s, "c497-history", "view")
    d.open("bob")
    assert s.wait_for(lambda: d.marks() == ("viewing", True), secs=10), f"marks {d.marks()}"
    s.click_text("menu:File")
    s.click_text("Version history")
    time.sleep(3)
    shot("history")
    s.key("Escape", settle=2.0)
    return {"the marks are still there": bool(s.wait_for(lambda: d.marks() == ("viewing", True), secs=10))}


def role(s, shot):
    d = Doc(s, "c497-role", "edit")
    d.open("bob")
    res = {"an editor sees the marks": d.marks() == ("editing", True)}
    owner = s.pw.request.new_context()
    for path, body in (("/api/login", {"username": "ada", "password": "adapassword"}), (f"/api/files/{d.id}/sharing", {"people": {"bob": "view"}})):
        r = owner.post(s.base + path, headers={"content-type": "application/json"}, data=json.dumps(body))
        assert r.status < 400, f"{path} {r.status}"
    seen = []
    res["a reader now"] = bool(s.wait_for(lambda: seen.append(d.marks()) or seen[-1][0] == "viewing", secs=40))
    time.sleep(1)
    seen.append(d.marks())
    shot("role")
    res["marks all the time"] = all(m for _, m in seen)
    return res


def own(s, shot):
    d = Doc(s, "c497-own", "view")
    d.open("ada")
    res = {"marks while editing": d.marks() == ("editing", True)}
    s.click_text("mode:dropdown")
    time.sleep(0.6)
    shot("mode-box")
    s.click_text("mode:Viewing")
    time.sleep(1)
    res["Viewing: as if accepted"] = d.marks() == ("viewing", False)
    s.click_text("mode:dropdown")
    time.sleep(0.6)
    s.click_text("mode:Editing")
    time.sleep(1)
    res["Editing: marks again"] = d.marks() == ("editing", True)
    return res


PARTS = {"reader": reader, "history": history, "role": role, "own": own}


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    names = [a for a in sys.argv[1:] if a in PARTS] or list(PARTS)
    print(f"SBK browser: {br}", flush=True)
    bad = 0
    for name in names:
        res = {}
        try:
            with Session(br, testn=None, base=os.environ.get("SBK_BASE"), outdir="shots", theme="light") as s:
                res = PARTS[name](s, lambda n: s.shot(f"{br}-{n}"))
        except Exception as e:
            res["error"] = False
            print(f"  [{br} {name}] {type(e).__name__}: {re.sub(chr(10), ' ', str(e))[:300]}", flush=True)
        ok = bool(res) and all(res.values())
        bad += not ok
        print(f"{'PASS' if ok else 'FAIL'} [{br}] {name}: {res}", flush=True)
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
