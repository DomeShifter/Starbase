"""Card-less verify of PR 85: an .xlsx with no xl/styles.xml opens silently in Sheets (no Heads up dialog).
Run: concatenate ~/.claude/tools/starbase_ui.py + this file, then starbase-browser-kit run JOB file. Chromium + Firefox.
Smoke: click a cell, type a value + Enter, wheel-scroll the grid. No formula is involved in this fix (no engine change)."""
import io, zipfile, json, time, os
def mk():
    b = io.BytesIO(); z = zipfile.ZipFile(b, "w", zipfile.ZIP_DEFLATED)
    z.writestr("[Content_Types].xml", '<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>')
    z.writestr("_rels/.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>')
    z.writestr("xl/workbook.xml", '<?xml version="1.0" encoding="UTF-8"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>')
    z.writestr("xl/_rels/workbook.xml.rels", '<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
    z.writestr("xl/worksheets/sheet1.xml", '<?xml version="1.0" encoding="UTF-8"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>hello</t></is></c><c r="B1"><v>42</v></c></row></sheetData></worksheet>')
    z.close(); return b.getvalue()
data = mk(); assert b"styles.xml" not in data
def run(br):
  with Session(br, base=os.environ["SBK_BASE"], outdir=f"shots/{br}", theme="dark") as s:
    s.sign_in("ada")
    name = f"nostyles-{br}-{int(time.time())}.xlsx"
    r = s.ctx.request.post(f"{s.base}/api/files?name={name}&folder=ada&as_is=1", data=data, headers={"content-type": "application/octet-stream"})
    print("upload", r.status, r.text()[:80]); fid = r.json()["id"]
    s.open("sheets", path=f"/?file={fid}&test"); s.pg.wait_for_timeout(4000)
    heads = False
    try: heads = s.pg.get_by_text("Heads up").first.is_visible()
    except Exception: pass
    t = s.snapshot("targets") or {}
    heads = heads or ("Edit anyway" in t)
    s.shot("opened")
    st = s.snapshot()
    print(f"RESULT {br}: heads_up={heads} keys={list(st)[:25] if isinstance(st, dict) else st}", flush=True)
    print("cells", json.dumps(st.get("cells") or st.get("grid") or {})[:300], "targets", list(t)[:30], flush=True)
    print("grid", json.dumps(st.get("grid"))[:300], "activeXY", st.get("activeXY"), "cell", json.dumps(st.get("cell"))[:200], flush=True)
    if heads: s.hook("Edit anyway") if False else s.click_text("Edit anyway"); s.pg.wait_for_timeout(800)
    # Smoke: click into the grid, type, wheel-scroll; each must take effect.
    a0 = s.snapshot("active"); axy = s.snapshot("activeXY")
    # activeXY = on-screen centre of the active cell (A1); click well to its right and below, in the empty grid.
    s.click_xy(axy[0] + 250, axy[1] + 80)
    a1 = s.snapshot("active")
    ok_click = bool(a1) and a1 != a0
    s.pg.keyboard.type("smoke77", delay=60); s.pg.keyboard.press("Enter"); s.pg.wait_for_timeout(1000)
    s.pg.keyboard.press("ArrowUp"); s.pg.wait_for_timeout(500)  # Enter moved the selection down; cells only lists the selection
    ok_type = bool(s.wait_for(lambda: "smoke77" in json.dumps(s.snapshot("cells")), secs=8))
    before = s.pg.screenshot()
    s.pg.mouse.move(600, 500); s.pg.mouse.wheel(0, 800); s.pg.wait_for_timeout(1000)
    ok_wheel = s.pg.screenshot() != before
    s.shot("smoke")
    print(f"SMOKE {br}: click={ok_click} (active {a0}->{a1}) type={ok_type} wheel={ok_wheel}", flush=True)
    assert ok_click and ok_type and ok_wheel, "smoke failed"
    print("after-ok", "Edit anyway" in (s.snapshot("targets") or {}), flush=True)
for b in ("chromium", "firefox"): run(b)
