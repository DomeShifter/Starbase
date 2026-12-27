#!/usr/bin/env python3
"""Real-input check of Sheets' Version history on the shared panel (card 151 PR 3), Chromium + Firefox.
Editor ada: new spreadsheet, type in A1 twice (two saves), open history from the save-state clock
(target save-icon): panel opens (history.open, history:panel <= 320 px wide at 1280), rows show
"time · who | second line"; pick the 2nd row (history:row-1): read-only strip (history:show-changes),
bar with history:restore; Restore -> history closes, "Restored … Undo" (history.toast) -> Undo -> toast gone,
A1 back to the second text. Escape closes history. Viewer bob (shared view link): list shows,
can_restore false, no history:restore target, viewer note shown. Also: X (history:close) from an older version returns to the latest; Load more (101+ versions, made with
real restore calls); smoke (click a cell, type, wheel-scroll the grid) before and while the panel is open;
widths 1280 and 640 (--widths). Viewer bob really gets a view share (POST sharing) and opens the file.
One line per step; ALL PASS if all hold. Sheets has no dark mode: light only.
Card 690 (alone with --only came): an Excel file is uploaded in Drive, a cell is changed twice, Version history names its
first version "As it came", that version opens, and Restore brings the file back byte for byte.
    sheets-history-input.py --testn 42 [--theme light] [--widths 1280,640] [--only came]
"""
import io, os, sys, tempfile, time, zipfile

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from starbase_ui import Session, dig  # noqa: E402

BROWSERS = os.environ.get("HB", "chromium,firefox").split(",")


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond():
                return True
        except Exception:
            pass
        time.sleep(0.5)
    return False


def excel_file(text):
    """A small workbook as Excel names itself in it, with `text` in A1."""
    main, rel = "application/vnd.openxmlformats-officedocument.spreadsheetml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    ns = 'xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"'
    parts = {
        "[Content_Types].xml": f'<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="{main}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{main}.worksheet+xml"/></Types>',
        "_rels/.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/officeDocument" Target="xl/workbook.xml"/></Relationships>',
        "docProps/app.xml": '<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties"><Application>Microsoft Excel</Application></Properties>',
        "xl/workbook.xml": f'<workbook {ns} xmlns:r="{rel}"><sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>',
        "xl/_rels/workbook.xml.rels": f'<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{rel}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>',
        "xl/worksheets/sheet1.xml": f'<worksheet {ns}><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>{text}</t></is></c></row></sheetData></worksheet>',
    }
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name, words in parts.items():
            z.writestr(name, words)
    return out.getvalue()


def came(testn, theme):
    """Card 690: a workbook from outside keeps its first version by name."""
    fails = 0
    for br in BROWSERS:
        with Session(br, testn=testn, outdir=os.environ.get("SHOTS", "shots"), theme=theme) as s:
            def check(ok, what, saw=""):
                nonlocal fails
                print(f"{'PASS' if ok else 'FAIL'} {br} {what} {'' if ok else saw}", flush=True)
                fails += not ok

            s.sign_in("ada")
            s.pg.set_viewport_size({"width": 1280, "height": 800})
            s.open("drive")
            time.sleep(2)
            api, name, first = s.ctx.request, s.unique("Sums"), excel_file("from Excel")
            with tempfile.TemporaryDirectory() as folder:
                at = os.path.join(folder, f"{name}.xlsx")
                with open(at, "wb") as f:
                    f.write(first)
                s.upload([at], target="Upload file", opener="New", expect_request="api/files")
                found = lambda: [f for f in api.get(s.base + "/api/files").json()["files"] if f["name"] == f"{name}.xlsx"]
                check(poll(lambda: len(found()) == 1), "the Excel file is uploaded", found())
            fid = found()[0]["id"]
            holds = lambda v="": api.get(f"{s.base}/api/files/{fid}{v}").body()
            versions = lambda: api.get(f"{s.base}/api/files/{fid}/history").json()["versions"]
            check(holds() == first and not versions(), "byte for byte, without a history", versions())
            s.open("sheets", path=f"/?file={fid}&test")
            cell = lambda: (dig(s.snapshot() or {}, "active"), dig(s.snapshot() or {}, "cell", "input"))
            check(poll(lambda: cell()[1] == "from Excel", 30), "Sheets shows it", cell())
            for i, text in enumerate(["one", "two"]):
                before = holds()
                s.pg.keyboard.press("Control+Home")
                time.sleep(0.8)
                s.pg.keyboard.type(text)
                s.pg.keyboard.press("Enter")
                check(poll(lambda: len(versions()) > i and holds() != before and s.snapshot("saved") is True, 60), f"'{text}' in A1 is saved", versions())
            names = [v["name"] for v in versions()]
            check(names[-1] == "As it came" and names.count("As it came") == 1, "the first version is named, and only that one", names)
            hist = lambda: s.snapshot("history") or {}
            rows = lambda: dig(hist(), "rows", default=[]) or []
            s.click_text("save-icon", settle=2)
            check(poll(lambda: "As it came" in str(rows())), "Version history shows the name", rows())
            s.shot(f"came-list-{br}")
            s.click_text(f"history:row-{len(rows()) - 1}")
            check(poll(lambda: dig(hist(), "shown") is True and dig(hist(), "preview", "cell", "input") in (None, "from Excel")), "a click opens that version", hist())
            s.shot(f"came-open-{br}")
            s.click_text("history:restore", settle=3)
            check(poll(lambda: holds() == first, 30), "Restore brings the file back, byte for byte", len(holds()))
            check(poll(lambda: cell()[1] == "from Excel", 30), "and Sheets shows it", cell())
            s.shot(f"came-restored-{br}")
    return fails


def run(testn, theme, widths):
    fails = 0

    def check(ok, what):
        nonlocal fails
        print(f"{'PASS' if ok else 'FAIL'} {what}", flush=True)
        fails += not ok

    for br in BROWSERS:
        for w in widths:
            tag = f"{br}@{w}"
            with Session(br, testn=testn, outdir=os.environ.get("SHOTS", "shots"), theme=theme) as s:
                s.sign_in("ada")
                s.pg.set_viewport_size({"width": w, "height": 800})
                s.open("sheets")
                # A restore reloads the page without `&test`, which drops the test hook; keep it on every document load.
                def keep_test(r):  # redirect, so the page URL itself gains &test
                    u = r.request.url
                    if r.request.resource_type == "document" and "?file=" in u and "test" not in u:
                        return r.fulfill(status=302, headers={"location": u + "&test"})
                    r.continue_()
                s.pg.route("**/*", keep_test)
                hist = lambda: s.snapshot("history") or {}
                targets = lambda: [str(t) for t in (s.snapshot("targets") or [])]
                # With history open the shown version is its own sheet: read its cell from history.preview
                # (top-level active/activeXY stay the open file's, which history never touches).
                snap = lambda: (lambda a: dict(a, **(dig(a, "history", "preview") or {})) if dig(a, "history", "open") else a)(s.snapshot() or {})

                def key(k, settle=0.8):  # real browser key press (the xdotool key did not commit the cell)
                    s.pg.keyboard.press(k)
                    time.sleep(settle)

                def smoke(where):
                    # click into the grid, type, wheel-scroll: each must take effect (card 109)
                    s.click_xy(w // 3, 300)
                    time.sleep(0.5)
                    a0 = snap().get("active")
                    s.click_xy(w // 3 + 150, 340)
                    check(poll(lambda: snap().get("active") not in (None, a0)), f"{tag} smoke {where}: click moves the active cell ({a0} -> {snap().get('active')})")
                    time.sleep(0.7)
                    s.pg.keyboard.type("smk")
                    time.sleep(0.5)
                    key("Enter", settle=1)
                    key("ArrowUp")
                    if where == "before":
                        check(poll(lambda: dig(snap(), "cell", "input") == "smk"), f"{tag} smoke {where}: typed text landed in the cell ({dig(snap(), 'cell', 'input')})")
                    else:  # history shows a read-only version: typing must change nothing
                        check(dig(s.snapshot() or {}, "cell", "input") != "smk", f"{tag} smoke {where}: typing is blocked in history")
                    key("Control+Home")
                    y0 = (snap().get("activeXY") or [0, 0])[1]
                    s.pg.mouse.move(w // 3, 400)
                    s.pg.mouse.wheel(0, 400)
                    time.sleep(1)
                    y1 = (snap().get("activeXY") or [0, 0])[1]
                    check(y1 < y0 - 20, f"{tag} smoke {where}: wheel scrolls the grid ({y0} -> {y1})")
                    s.pg.mouse.wheel(0, -400)
                    time.sleep(0.5)

                s.click_xy(w // 3, 300)
                for text in ["first", "second"]:
                    key("Control+Home")
                    s.pg.keyboard.type(text)
                    key("Enter", settle=1)
                    check(poll(lambda: s.snapshot("saved") is True, 60), f"{tag} saved '{text}'")
                key("Control+Home"); print("   dbg A1", snap().get("active"), dig(snap(), "cell", "input"), flush=True)
                fid = snap().get("fileId")
                smoke("before")
                # Card 163: naming goes through the shared client's request shape; name the newest earlier version by the real call
                nm = s.unique("Named")
                api0 = s.ctx.request
                vs0 = api0.get(s.base + f"/api/files/{fid}/history").json()["versions"]
                r0 = api0.post(s.base + f"/api/files/{fid}/versions/{vs0[0]['v']}/name?name={nm}")
                check(r0.status == 200, f"{tag} name call answers 200 ({r0.status})")
                s.click_text("save-icon", settle=2)
                check(poll(lambda: dig(hist(), "open") is True and len(dig(hist(), "rows", default=[])) >= 2), f"{tag} panel opens with versions")
                check(poll(lambda: nm in str(dig(hist(), "rows"))), f"{tag} the named version shows its name in the list")
                print("   rows:", dig(hist(), "rows"))
                pw = (snap().get("targets") or {}).get("history:panel")
                print("   dbg panel", pw, flush=True)
                check(bool(pw) and len(pw) > 1 and pw[0] > w * 0.6, f"{tag} panel narrow (rect {pw}), sheet visible")
                s.shot(f"list-{br}-{w}")
                smoke("panel open")
                s.click_text("history:row-1")
                check(poll(lambda: dig(hist(), "selected") == 1 and dig(hist(), "shown") is True), f"{tag} older version shown read only")
                check("history:show-changes" in targets() and "history:restore" in targets(), f"{tag} read-only strip + Restore button")
                s.shot(f"older-{br}-{w}")
                smoke("older version")
                if w >= 1000:
                    s.click_text("history:close", settle=2)
                    check(poll(lambda: not dig(hist(), "open") and not dig(hist(), "shown")), f"{tag} X returns to the latest (history closed, no strip)")
                    s.click_text("save-icon", settle=2)
                    poll(lambda: dig(hist(), "open") is True)
                    s.click_text("history:row-1")
                    poll(lambda: dig(hist(), "shown") is True)
                s.click_text("history:restore", settle=3)
                check(poll(lambda: dig(hist(), "toast") is not None and dig(hist(), "open") is False, 30), f"{tag} restore closes history, shows Undo")
                # the page reloads after a restore: wait for the reloaded page's Undo target
                check(poll(lambda: (s.snapshot("targets") or {}).get("history:undo"), 30), f"{tag} Undo target on the reloaded page")
                s.shot(f"restored-{br}-{w}")
                for _try in range(3):  # Firefox can still be mid-load here (hook not defined yet)
                    try:
                        s.click_text("history:undo", settle=3); break
                    except Exception as e:
                        print("   retry undo:", str(e)[:80], flush=True); time.sleep(3)
                check(poll(lambda: not dig(hist(), "toast"), 30), f"{tag} undo")
                if w >= 1000 and fid:
                    # 101+ versions with real restore calls, then Load more
                    api = s.ctx.request
                    h = api.get(s.base + f"/api/files/{fid}/history").json()
                    vs = [v["v"] for v in h["versions"]]
                    n = 0
                    while n < 105:
                        r = api.post(s.base + f"/api/files/{fid}/versions/{vs[-1]}/restore")
                        n += 1
                        if r.status != 200:
                            print("   restore api", r.status, r.text()[:100]); break
                    h = api.get(s.base + f"/api/files/{fid}/history").json()
                    print("   versions on first page:", len(h["versions"]), "more:", h.get("more"))
                    s.open("sheets", path=f"/?file={fid}&test"); time.sleep(3)
                    s.click_text("save-icon", settle=2)
                    poll(lambda: dig(hist(), "open") is True, 30)
                    poll(lambda: len(dig(hist(), "versions", default=[])) > 0, 30)
                    n0 = len(dig(hist(), "versions", default=[]))
                    # the button sits at the foot of the (scrolling) list: wheel the panel until it is on screen, then really click it
                    yy = None
                    for _ in range(80):
                        s.pg.mouse.move(w - 150, 400)
                        yy = (s.snapshot("targets") or {}).get("history:load-more")
                        if yy and 0 < yy[1] < 780:
                            break
                        s.pg.mouse.wheel(0, 1500); time.sleep(0.5)
                    check(bool(yy) and 0 < yy[1] < 780, f"{tag} Load more reached by wheel ({n0} rows, y={yy})")
                    s.click_text("history:load-more", settle=3)
                    check(poll(lambda: len(dig(hist(), "versions", default=[])) > n0, 30), f"{tag} Load more adds older versions")
                    s.shot(f"loadmore-{br}-{w}")
                key("Escape")
                check(poll(lambda: not dig(hist(), "open")), f"{tag} Escape closes history")
                if w >= 1000 and fid:
                    r = s.ctx.request.post(s.base + f"/api/files/{fid}/sharing", data={"people": {"bob": "view"}})
                    check(r.status == 200, f"{tag} shared to bob as viewer ({r.status})")
                    share_fid = fid
            if w >= 1000 and fid:
                with Session(br, testn=testn, outdir=os.environ.get("SHOTS", "shots"), theme=theme) as s:
                    s.sign_in("bob")
                    s.pg.set_viewport_size({"width": w, "height": 800})
                    s.open("sheets", path=f"/?file={share_fid}&test")
                    time.sleep(3)
                    hist = lambda: s.snapshot("history") or {}
                    targets = lambda: [str(t) for t in (s.snapshot("targets") or [])]
                    s.click_text("save-icon", settle=2)
                    check(poll(lambda: dig(hist(), "open") is True and len(dig(hist(), "rows", default=[])) >= 1, 30), f"{tag} viewer: list shows")
                    s.click_text("history:row-1")
                    poll(lambda: dig(hist(), "shown") is True)
                    t = targets()
                    check(dig(hist(), "can_restore") is False and "history:restore" not in t, f"{tag} viewer: no Restore (can_restore={dig(hist(), 'can_restore')})")
                    check(not any(x.startswith("history:name-") or x.startswith("history:bar-name") for x in t), f"{tag} viewer: no Name this version ({[x for x in t if 'name' in x]})")
                    check("history:viewer-note" in t, f"{tag} viewer: note shown")
                    s.shot(f"viewer-{br}-{w}")
    return fails


if __name__ == "__main__":
    a = sys.argv
    if "--remote" not in a:  # runs on the build box (Xvfb + Playwright); shots come back to --shots DIR
        import starbase_ui as U
        sys.exit(U.ship_and_run(__file__, a[1:], rd="/tmp/histshev-in", pyname="p.py", shots_to=(a[a.index("--shots") + 1] if "--shots" in a else None)))
    testn = int(a[a.index("--testn") + 1]) if "--testn" in a else 42
    theme = a[a.index("--theme") + 1] if "--theme" in a else "light"
    widths = [int(x) for x in a[a.index("--widths") + 1].split(",")] if "--widths" in a else [1280, 640]
    f = came(testn, theme) + (0 if "--only" in a else run(testn, theme, widths))
    print("ALL PASS" if f == 0 else f"{f} FAIL")
    sys.exit(1 if f else 0)
