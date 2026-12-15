#!/usr/bin/env python3
"""Card 355 S3f (list E, wasm start-up + real network): a public Sheets link opened signed out, and signed in as a second user.
The page's WHOLE network log may hold only the app's static files and /api/public/<token>/{meta,content} (the content request once
for the document). Never /api/info, /api/users, /api/files, /api/live, /api/grammar, nor another host.
Run: SBK_BROWSER=chromium|firefox SLOT=s355f ~/.claude/tools/starbase-browser-kit run JOB testing/card355-s3f-public-sheets-input.py
Exit 1 on a FAIL, 3 when set-up fails (the test is broken, not the product)."""
import io, json, re, sys, time, zipfile
from urllib.parse import urlparse
from starbase_browser import session

FAILS = []
def check(ok, what, d=""):
    print(("PASS " if ok else "FAIL ") + what, str(d)[:400], flush=True)
    if not ok:
        FAILS.append(what)
        if what.startswith("setup:"): print("INVALID: " + what, flush=True)
    return ok

def xlsx():
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
        z.writestr("_rels/.rels", '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        z.writestr("xl/workbook.xml", '<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Budget" sheetId="1" r:id="rId1"/></sheets></workbook>')
        z.writestr("xl/_rels/workbook.xml.rels", '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
        z.writestr("xl/worksheets/sheet1.xml", '<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Income</t></is></c><c r="B1"><v>2400</v></c><c r="C1"><f>B1*2</f><v>4800</v></c></row></sheetData></worksheet>')
    return b.getvalue()

BAD = re.compile(r"^/api/(info|users|files|live|grammar|login|me|settings|bin|folders|sharing|words)")

def run_page(s, ctx, token, label):
    page = ctx.new_page()
    seen = []
    page.on("request", lambda r: seen.append(r.url))
    page.goto(s.base + f"/api/public/{token}", wait_until="commit")
    time.sleep(25)  # the wasm app starts, asks meta then content, draws
    # Real typing and double-clicking in a cell must open no editor and ask the server for nothing.
    page.mouse.click(300, 300); page.keyboard.type("abc"); page.keyboard.press("Enter"); page.keyboard.press("F2")
    page.mouse.dblclick(300, 300); time.sleep(4)
    page.screenshot(path=f"{s.shots}/public-{label}.png")
    base = urlparse(s.base)
    others = [u for u in seen if urlparse(u).netloc != base.netloc and not u.startswith(("data:", "blob:"))]
    paths = [urlparse(u).path for u in seen if urlparse(u).netloc == base.netloc]
    api = [p for p in paths if p.startswith("/api/")]
    check(not others, f"{label}: no request to another site", others)
    ok_api = {f"/api/public/{token}", f"/api/public/{token}/meta", f"/api/public/{token}/content"}
    check(all(p in ok_api for p in api), f"{label}: the only /api/ addresses are the link's own meta and content", api)
    check(not [p for p in api if BAD.match(p)], f"{label}: no sign-in, files, live or grammar call", api)
    check(sum(p.endswith("/content") for p in api) == 1, f"{label}: the file is fetched once", api)
    check(sum(p.endswith("/meta") for p in api) >= 1, f"{label}: meta was asked", api)
    page.close()

with session(verify_theme=False) as s:
    own = s.owner_ctx()
    name = s.unique("s355f") + ".xlsx"
    r = own.request.post(s.base + f"/api/files?name={name}&folder=ada&as_is=1", data=xlsx(), headers={"content-type": "application/octet-stream"})
    if not check(r.ok, "setup: upload", r.status): sys.exit(3)
    fid = [f["id"] for f in own.request.get(s.base + "/api/files").json()["files"] if f["name"] == name][0]
    r = own.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"public": {"on": True, "no_download": True}}), headers={"Content-Type": "application/json"})
    pub = (r.json() or {}).get("public") or {}
    token = pub.get("token") or ""
    if not check(bool(token), "setup: public link token", r.text()[:200]): sys.exit(3)
    anon = s.browser.new_context(viewport={"width": 1300, "height": 900})
    run_page(s, anon, token, "signed-out")
    run_page(s, s.ctx, token, "signed-in")
sys.exit(1 if FAILS else 0)
