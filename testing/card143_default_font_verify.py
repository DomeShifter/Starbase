#!/usr/bin/env python3
"""Card 143 verify (one default font for new files: Roboto): real input, Chromium + Firefox, 1280/960/640.

Run:  python3 testing/card143_default_font_verify.py http://<test server> [--browser chromium|firefox] [--shots DIR]
(ships itself + starbase_ui to CT105, signs in as ada.)

Per width: a NEW Sheet, Doc and Presentation (Drive's own ?new=1 links, so the file is made on the server) each
report font Roboto and no unsaved mark; then smoke: click into the main content, type, Ctrl+B (bold reported),
wheel-scroll (the content moves). Slides also once in dark. Then an existing deck whose theme font is Inter
opens in Inter, not changed. Shots: <app>-<w>[-dark].png (full page; the toolbar is cropped and stacked locally)."""
import io, re, sys, os, time, zipfile
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/b143v", pyname="p.py",
                            shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
tag = ""


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + f"[{br} {tag}] {name}" + ("" if ok else f" ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(f"{tag}: {name}")


def font(st):
    for path in (("shell", "toolbar", "font"), ("format", "font")):
        v = U.dig(st, *path)
        if isinstance(v, str) and v:
            return v
    return None


def dirty(s):
    if s.hookname == "starslides":
        d = s.snapshot("documents")
        if not d:
            return "no documents in snapshot"
        return any(x.get("dirty") for x in d)
    return s.snapshot("dirty")


def wait_font(s, want, secs=20):
    s.wait_for(lambda: font(s.snapshot()) == want, secs=secs)
    return font(s.snapshot())


def changed_by_wheel(s, x, y, clip):
    before = s.pg.screenshot(clip=clip)
    s.pg.mouse.move(x, y)
    s.pg.mouse.wheel(0, 700)
    time.sleep(1.2)
    return s.pg.screenshot(clip=clip) != before


def sheets(s, w, h):
    s.open("sheets")
    check("new sheet font is Roboto", wait_font(s, "Roboto") == "Roboto", font(s.snapshot()))
    check("new sheet has no unsaved mark", dirty(s) is False, dirty(s))
    a0 = s.snapshot("active")
    s.click_xy(w * 0.35, h * 0.5)
    check("click moves the active cell", s.snapshot("active") not in (None, a0), (a0, s.snapshot("active")))
    s.pg.keyboard.type("Roboto143", delay=40)
    s.pg.keyboard.press("Enter"); time.sleep(0.8); s.pg.keyboard.press("ArrowUp"); time.sleep(0.8)
    check("typed text lands in the cell", s.wait_for(lambda: "Roboto143" in str(s.snapshot("cell")), secs=8), s.snapshot("cell"))
    s.pg.keyboard.press("Control+b"); time.sleep(1)
    check("Ctrl+B makes the cell bold", U.dig(s.snapshot(), "format", "bold") is True, s.snapshot("format"))
    check("font still Roboto after typing", font(s.snapshot()) == "Roboto", font(s.snapshot()))
    s.shot(f"sheets-{w}")
    check("wheel scrolls the grid", changed_by_wheel(s, w * 0.5, h * 0.6, {"x": 0, "y": h * 0.3, "width": w, "height": h * 0.6}))


def docs(s, w, h):
    s.open("docs")
    check("new document font is Roboto", wait_font(s, "Roboto") == "Roboto", font(s.snapshot()))
    check("new document has no unsaved mark", dirty(s) is False, dirty(s))
    r = (U.dig(s.snapshot(), "shell", "pageRects") or [None])[0]
    if not r:
        check("page rectangle in snapshot", False, "shell.pageRects missing"); return
    x, y = r[0] + r[2] / 2, max(r[1] + 80, 260)
    s.click_xy(x, y)
    s.pg.keyboard.type("Plain words ", delay=30)
    s.pg.keyboard.press("Control+b"); s.pg.keyboard.type("Bold words", delay=30); time.sleep(1)
    st = s.snapshot()
    check("typed text reached the document", "Plain words Bold words" in (st.get("text") or ""), (st.get("text") or "")[-80:])
    check("Ctrl+B: toolbar shows bold", U.dig(st, "shell", "toolbar", "bold") is True, U.dig(st, "shell", "toolbar"))
    check("typed text is Roboto", font(st) == "Roboto", font(st))
    s.shot(f"docs-{w}")
    for _ in range(45): s.pg.keyboard.press("Enter")
    s.hook("caret.docStart"); time.sleep(1)
    y0 = (U.dig(s.snapshot(), "shell", "pageRects") or [[0, 0]])[0][1]
    s.pg.mouse.move(x, y); s.pg.mouse.wheel(0, 600); time.sleep(1.2)
    y1 = (U.dig(s.snapshot(), "shell", "pageRects") or [[0, 0]])[0][1]
    check("wheel scrolls the page", y1 < y0 - 50, (y0, y1))


def slides(s, w, h, suffix=""):
    s.open("slides")
    check("new presentation font is Roboto", wait_font(s, "Roboto") == "Roboto", font(s.snapshot()))
    check("new presentation has no unsaved mark", dirty(s) is False, s.snapshot("documents"))
    check("Roboto is drawable", "Roboto" in (s.snapshot("fonts") or []), s.snapshot("fonts"))
    # The new file arrives from the server after the app is up: wait for it before clicking.
    s.wait_for(lambda: "Untitled presentation" in str(s.snapshot("documents")), secs=30); time.sleep(2)
    # The title box: upper middle of the slide canvas (the slide list is wider at 640, so the canvas sits lower right).
    s.click_xy(*((w * 0.69, h * 0.51) if w < 900 else (w * 0.6, h * 0.4))); time.sleep(1)
    s.pg.keyboard.type("Hello Roboto", delay=40); time.sleep(1)
    check("typing into a text box marks the deck changed", dirty(s) is True, s.snapshot("documents"))
    check("typed text is Roboto", font(s.snapshot()) == "Roboto", s.snapshot("format"))
    s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Control+b"); time.sleep(1)
    check("Ctrl+B: format shows bold", U.dig(s.snapshot(), "format", "bold") is True, s.snapshot("format"))
    s.shot(f"slides-{w}{suffix}")
    s.key("Escape"); s.key("Escape")
    n0 = s.snapshot("slides") or 0
    for _ in range(9):  # setup only (the smoke is the wheel below): the slide.new command
        s.hook("slide.new"); time.sleep(0.3)
    time.sleep(1)
    n1 = s.snapshot("slides") or 0
    check("slides were added", n1 >= n0 + 8, (n0, n1))
    check("wheel scrolls the slide list", changed_by_wheel(s, w * 0.07, h * 0.6, {"x": 0, "y": h * 0.15, "width": w * 0.16, "height": h * 0.8}))


def inter_deck(s):
    r = s.ctx.request.post(s.base + "/api/templates/plain-deck")
    assert r.status == 201, f"template: {r.status}"
    src = s.ctx.request.get(s.base + f"/api/files/{r.json()['id']}").body()
    out = io.BytesIO()
    with zipfile.ZipFile(io.BytesIO(src)) as zin, zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if re.match(r"ppt/theme/theme\d+\.xml$", item.filename):
                data = re.sub(rb'(<a:latin typeface=")[^"]*(")', rb"\1Inter\2", data)
            zout.writestr(item, data)
    up = s.ctx.request.post(s.base + f"/api/files?name=Old%20Inter%20deck%20{br}.pptx&as_is=1", data=out.getvalue(),
                            headers={"content-type": "application/octet-stream"})
    assert up.status in (200, 201), f"upload: {up.status}"
    return up.json()["id"]


H = 800
with U.Session(br, base=base, theme="light") as s:
    s.sign_in("ada")
    for w in (1280, 960, 640):
        s.pg.set_viewport_size({"width": w, "height": H}); time.sleep(1)
        for name, fn in (("sheets", sheets), ("docs", docs), ("slides", slides)):
            tag = f"{name} {w}"
            try:
                fn(s, w, H)
            except Exception as e:
                check("ran without error", False, repr(e))
    tag = "old deck"
    s.pg.set_viewport_size({"width": 1280, "height": H})
    fid = inter_deck(s)
    s.open("slides", path=f"/slides/?file={fid}&test")
    got = wait_font(s, "Inter")
    check("existing Inter deck still Inter", got == "Inter", got)
    check("existing deck not unsaved", dirty(s) is False, s.snapshot("documents"))
    s.shot("slides-old-deck")
with U.Session(br, base=base, theme="dark") as s:
    s.sign_in("ada")
    s.pg.set_viewport_size({"width": 1280, "height": H})
    tag = "slides dark"
    try:
        slides(s, 1280, H, "-dark")
        check("dark theme active", U.dig(s.snapshot(), "theme", "dark") is True, s.snapshot("theme"))
    except Exception as e:
        check("ran without error", False, repr(e))
print("FAILED: " + ", ".join(fails) if fails else "ALL PASS", flush=True)
sys.exit(1 if fails else 0)
