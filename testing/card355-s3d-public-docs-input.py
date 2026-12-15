#!/usr/bin/env python3
"""Card 355 S3d (list E, wasm start-up + real network): a public Docs link opened signed out, and signed in as a second user.
The page's WHOLE network log may hold only the app's static files and /api/public/<token>/{meta,content} (the content request once
for the document). Never /api/info, /api/users, /api/files, /api/live, /api/grammar, nor another host. Then the visitor
clicks in the document, presses Ctrl+A and Ctrl+C, types a letter, pastes and double-clicks: with View only on nothing
reaches the clipboard; with download allowed the text does; the network log stays the same either way.
Run: SBK_BROWSER=chromium|firefox SLOT=s355d ~/.claude/tools/starbase-browser-kit run JOB testing/card355-s3d-public-docs-input.py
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

def docx():
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED) as z:
        z.writestr("[Content_Types].xml", '<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
        z.writestr("_rels/.rels", '<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
        z.writestr("word/document.xml", '<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Spring season plan</w:t></w:r></w:p></w:body></w:document>')
    return b.getvalue()

BAD = re.compile(r"^/api/(info|users|files|live|grammar|login|me|settings|bin|folders|sharing)")

# Every write to the clipboard the page makes (eframe: navigator.clipboard.writeText; a copy event's setData).
HOOK = """(() => { window.__copied = [];
  const c = {writeText: t => { window.__copied.push(String(t)); return Promise.resolve(); }, readText: () => Promise.resolve('')};
  try { Object.defineProperty(navigator, 'clipboard', {value: c, configurable: true}); } catch (e) { navigator.clipboard.writeText = c.writeText; }
  const set = DataTransfer.prototype.setData;
  DataTransfer.prototype.setData = function (k, v) { window.__copied.push(String(v)); return set.call(this, k, v); };
})()"""

def run_page(s, ctx, token, label, copy_allowed):
    page = ctx.new_page()
    page.add_init_script(HOOK)
    seen = []
    page.on("request", lambda r: seen.append(r.url))
    page.goto(s.base + f"/api/public/{token}", wait_until="commit")
    time.sleep(25)  # the wasm app starts, asks meta then content, draws
    page.screenshot(path=f"{s.shots}/public-{label}.png")
    if not check(page.evaluate("Array.isArray(window.__copied)"), f"setup: {label}: clipboard hook installed"): sys.exit(3)
    # The visitor in the document: select all, copy; type, paste, double-click.
    page.mouse.click(650, 420); time.sleep(0.8)
    page.keyboard.press("Control+a"); time.sleep(0.6)
    page.keyboard.press("Control+c"); time.sleep(1.5)
    copied = page.evaluate("window.__copied.slice()")
    if copy_allowed:
        check(any("Spring season plan" in c for c in copied), f"{label}: download allowed: Ctrl+A, Ctrl+C copies the text", copied)
    else:
        check(not any("Spring" in c for c in copied), f"{label}: View only: Ctrl+A, Ctrl+C copies nothing", copied)
    page.keyboard.type("x"); time.sleep(0.5)
    page.keyboard.press("Control+v"); time.sleep(0.8)
    page.mouse.dblclick(650, 420); time.sleep(1.5)
    page.screenshot(path=f"{s.shots}/public-{label}-after-input.png")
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

def shared(s, own, no_download):
    name = s.unique("s355d") + (".viewonly" if no_download else ".dl") + ".docx"
    r = own.request.post(s.base + f"/api/files?name={name}&folder=ada&as_is=1", data=docx(), headers={"content-type": "application/octet-stream"})
    if not check(r.ok, "setup: upload", r.status): sys.exit(3)
    fid = [f["id"] for f in own.request.get(s.base + "/api/files").json()["files"] if f["name"] == name][0]
    r = own.request.post(s.base + f"/api/files/{fid}/sharing", data=json.dumps({"public": {"on": True, "no_download": no_download}}), headers={"Content-Type": "application/json"})
    pub = (r.json() or {}).get("public") or {}
    token = pub.get("token") or ""
    if not check(bool(token), "setup: public link token", r.text()[:200]): sys.exit(3)
    return token

with session(verify_theme=False) as s:
    own = s.owner_ctx()
    view_only, download = shared(s, own, True), shared(s, own, False)
    # A fresh context each time: no clipboard or storage carried between runs.
    run_page(s, s.browser.new_context(viewport={"width": 1300, "height": 900}), view_only, "signed-out-view-only", False)
    run_page(s, s.ctx, view_only, "signed-in-view-only", False)
    run_page(s, s.browser.new_context(viewport={"width": 1300, "height": 900}), download, "signed-out-download", True)
sys.exit(1 if FAILS else 0)
