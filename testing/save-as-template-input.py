#!/usr/bin/env python3
"""Card 629: Save as template and New document from it, with real clicks and keys in Drive.
Run:  starbase-browser-kit run JOB testing/save-as-template-input.py     (SBK_BROWSER=firefox for the second browser)
1 ada right-clicks a Word file with comments > Save as template > the message, nothing opens, one file with the mark;
2 New document from it, keyboard only in the window > the new document opens in Docs with the text; no comments in either file;
3 bob, with "Can view" on the template, makes his own document from it; without it he gets the 404 of a made-up id;
4 pictures: light, dark, 1200 px wide, a very long name."""
import io, json, os, sys, time, urllib.parse, zipfile
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, click_target, context_menu, home, targets, wait_target

NEEDS = {"users": ["ada", "bob"]}
W = "http://schemas.openxmlformats.org/wordprocessingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/package/2006"
M = "application/vnd.openxmlformats-officedocument.wordprocessingml"
HEAD = '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>'
TEXT = "Dear neighbour, the allotment meets on Friday."


def docx():
    out = io.BytesIO()
    rel = lambda i, kind, to: f'<Relationship Id="{i}" Type="{R}/{kind}" Target="{to}"/>'
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", f'{HEAD}<Types xmlns="{P}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="{M}.document.main+xml"/><Override PartName="/word/comments.xml" ContentType="{M}.comments+xml"/></Types>')
        z.writestr("_rels/.rels", f'{HEAD}<Relationships xmlns="{P}/relationships">{rel("r1", "officeDocument", "word/document.xml")}</Relationships>')
        z.writestr("word/_rels/document.xml.rels", f'{HEAD}<Relationships xmlns="{P}/relationships">{rel("r1", "comments", "comments.xml")}</Relationships>')
        z.writestr("word/document.xml", f'{HEAD}<w:document xmlns:w="{W}"><w:body><w:p><w:commentRangeStart w:id="0"/><w:r><w:t>{TEXT}</w:t></w:r><w:commentRangeEnd w:id="0"/><w:r><w:commentReference w:id="0"/></w:r></w:p><w:sectPr/></w:body></w:document>')
        z.writestr("word/comments.xml", f'{HEAD}<w:comments xmlns:w="{W}"><w:comment w:id="0" w:author="Reviewer" w:date="2026-01-01T00:00:00Z"><w:p><w:r><w:t>PRIVATEREMARK</w:t></w:r></w:p></w:comment></w:comments>')
    return out.getvalue()


def files(s):
    r = s.ctx.request.get(s.base + "/api/files")
    assert r.status == 200, r.status
    return r.json()["files"]


def named(s, name, folder):
    return [f for f in files(s) if f["name"] == name and f["folder"] == folder]


def raw(s, fid):
    r = s.ctx.request.get(f"{s.base}/api/files/{fid}")
    assert r.status == 200, r.status
    return r.body()


def check_copy(s, fid, kind, keep):
    b = raw(s, fid)
    open(os.path.join(s.outdir, keep), "wb").write(b)
    z = zipfile.ZipFile(io.BytesIO(b))
    all_ = b"".join(z.read(n) for n in z.namelist())
    s.need(z.testzip() is None and TEXT.encode() in all_, f"{keep}: whole, with the text")
    s.need(b"PRIVATEREMARK" not in all_ and b"omment" not in all_, f"{keep}: no comments or marks of them")
    s.need(f"{M}.{kind}.main+xml".encode() in z.read("[Content_Types].xml"), f"{keep}: is a {kind}")


def go(s, folder):
    s.open("drive", path="/?test&dir=" + urllib.parse.quote(folder))


def until(s, what, fn, secs=25):
    end = time.time() + secs
    while time.time() < end:
        got = fn()
        if got: return s.need(got, what)
        time.sleep(0.5)
    s.need(False, what)


def main():
    br = os.environ.get("SBK_BROWSER") or "chromium"
    with Session(theme="light") as s:
        with s.setup():
            s.sign_in("ada")
            folder = s.new_folder("Letters")
            doc = s.unique("Club letter")
            q = lambda n: urllib.parse.urlencode({"name": n, "folder": folder, "as_is": 1})
            r = s.ctx.request.post(f"{s.base}/api/files?{q(doc + '.docx')}", data=docx())
            s.need(r.status == 201, "a Word file with a comment", r.status)
            src = r.json()["id"]
            before = raw(s, src)
            go(s, folder)
            wait_target(s, f"item:{doc}.docx")
        s.shot(f"{br}-0-folder")
        context_menu(s, doc + ".docx", "Save as template")
        wait_target(s, "new:title:Save as template")
        s.shot(f"{br}-1-window-light")
        pages = len(s.ctx.pages)
        click_target(s, "new:create")
        until(s, "one template beside the file", lambda: len(named(s, doc + ".dotx", folder)) == 1)
        until(s, "the mark after its name", lambda: f"drive:template-mark:{doc}" in targets(s))
        s.need("drive" in s.pg.url or "/docs/" not in s.pg.url, "nothing opened", s.pg.url)
        s.need(len(s.ctx.pages) == pages, "no tab opened")
        s.shot(f"{br}-2-message-light")
        t = named(s, doc + ".dotx", folder)[0]["id"]
        check_copy(s, t, "template", f"{br}-template.dotx")
        s.need(raw(s, src) == before, "the document itself is unchanged")

        context_menu(s, doc + ".dotx", "New document from it")
        wait_target(s, "new:title:New document")
        s.shot(f"{br}-3-from-light")
        name = s.unique("Invitation")
        s.pg.keyboard.type(name, delay=30)
        s.pg.keyboard.press("Enter")
        s.pg.wait_for_url("**/docs/**", timeout=60000)
        time.sleep(6)
        s.shot(f"{br}-4-docs-opened")
        at = s.pg.url[len(s.base):]
        s.need("file=" in at, "Drive opened a document", at)
        s.open("docs", path=at + "&test")  # the same page with its test hook, to read the text
        until(s, "the new document is open with the text", lambda: TEXT in json.dumps(s.snapshot()), 40)
        s.shot(f"{br}-4-docs")
        new = named(s, name + ".docx", "ada")
        s.need(len(new) == 1, "one new document, in My files")
        check_copy(s, new[0]["id"], "document", f"{br}-document.docx")

        long = s.unique("Committee and allotment letter to all the neighbours of the lower field " * 2).strip()
        r = s.ctx.request.post(f"{s.base}/api/files?{q(long + '.docx')}", data=docx())
        s.need(r.status == 201, "a very long name")
        r = s.ctx.request.post(f"{s.base}/api/new?" + urllib.parse.urlencode({"kind": "doc", "name": long, "folder": folder, "template": "file:" + r.json()["id"], "as": "template", "token": s.unique("long")}))
        s.need(r.status == 201, "a template of it")
        ask = lambda i, tok: s.ctx.request.post(f"{s.base}/api/new?" + urllib.parse.urlencode({"kind": "doc", "name": "Mine", "folder": "", "template": "file:" + i, "token": s.unique(tok)}))
        s.sign_in("bob")
        a, b = ask(t, "no"), ask("0000000000000000", "none")
        s.need((a.status, a.body()) == (404, b.body()) and b.status == 404, "not shared: the answer of a made-up id", a.status)
        s.sign_in("ada")
        r = s.ctx.request.post(f"{s.base}/api/files/{t}/sharing", data=json.dumps({"people": {"bob": "view"}}), headers={"content-type": "application/json"})
        s.need(r.status == 200, "ada shares it with bob: Can view", r.status)

    for look in ("light", "dark"):
        with Session(theme=look) as s:
            s.sign_in("ada")
            s.pg.set_viewport_size({"width": 1200, "height": 800})
            go(s, folder)
            wait_target(s, f"item:{doc}.dotx")
            s.shot(f"{br}-5-grid-1200-{look}")
            context_menu(s, long + ".dotx", "New document from it")
            wait_target(s, "new:title:New document")
            s.shot(f"{br}-6-long-1200-{look}")
            s.pg.keyboard.press("Escape")
            time.sleep(1)
            context_menu(s, doc + ".docx", "Save as template")
            wait_target(s, "new:title:Save as template")
            s.shot(f"{br}-7-save-1200-{look}")

    with Session(theme="light") as s:
        s.sign_in("bob")
        s.open("drive", path="/?test")
        s.hook("home:shared", on=True)
        wait_target(s, f"item:{doc}.dotx")
        s.shot(f"{br}-8-bob-shared")
        context_menu(s, doc + ".dotx", "New document from it")
        wait_target(s, "new:title:New document")
        mine = s.unique("Bobs invitation")
        s.pg.keyboard.type(mine, delay=30)
        click_target(s, "new:create")
        s.pg.wait_for_url("**/docs/**", timeout=60000)
        got = until(s, "bob has his own document", lambda: named(s, mine + ".docx", "bob"))
        check_copy(s, got[0]["id"], "document", f"{br}-bob.docx")
    print("PASS save-as-template", br, flush=True)


main()
