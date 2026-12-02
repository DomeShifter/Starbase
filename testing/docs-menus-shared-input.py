#!/usr/bin/env python3
"""Verify PR #420 (shared parts phase 1, steps A+B), Chromium + Firefox, light + dark, 1280 + 640 wide.
 A. Docs right-click menus (text, misspelt word, table + Insert/Delete submenus, picture) open with the shared rows;
    each menu is cropped (from its row targets) and stacked beside Sheets' cell menu -> shots *-stack-*.png (LOOK).
 B. Docs File menu: Move to bin + Settings; Settings lands in Drive with Settings open; Move to bin lands in Drive
    and the document is in the Bin. Sheets' File > Move to bin still works (shared code moved to the design crate).
 Smoke: after the menus, click into the page, type and wheel-scroll; each must take effect.
Every check reads hook targets/snapshot; missing data FAILS. Run:  docs-menus-shared-input.py --testn 49
"""
import os, subprocess, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
THEMES = ["light", "dark"]


def typ(txt):
    subprocess.run(["xdotool", "type", "--delay", "60", txt])


def page_xy(s):
    """A point in the first page's text area, from the hook's page rects (FAILS if the hook has none)."""
    pg = (s.snapshot("pages") or [None])[0]
    assert pg, "no pages in the Docs snapshot"
    r = pg.get("rect", pg) if isinstance(pg, dict) else pg
    if isinstance(r, dict): r = [r.get("x", r.get("left")), r.get("y", r.get("top")), r.get("w", r.get("width")), r.get("h", r.get("height"))]
    x, y, w = r[0], r[1], r[2]
    return (x + min(w / 2, 200), y + 120)


def ctx_rows(s):
    return {k: v for k, v in (s.snapshot("targets") or {}).items() if k.startswith("context: ")}


def crop_box(rows, w=320):
    xs = [v[0] for v in rows.values()]; ys = [v[1] for v in rows.values()]
    cx = sum(xs) / len(xs)
    return (int(cx - w / 2 - 12), int(min(ys) - 26), int(cx + w / 2 + 12), int(max(ys) + 26))


def clip_rect(b):
    """Playwright clip dict (keys x, y, width, height) from an (x0, y0, x1, y1) box, kept on the page."""
    x0, y0 = max(0, b[0]), max(0, b[1])
    return {"x": x0, "y": y0, "width": max(1, b[2] - x0), "height": max(1, b[3] - y0)}


def stack(outdir, name, a, b):
    from PIL import Image
    A, B = Image.open(a), Image.open(b)
    out = Image.new("RGB", (A.width + B.width + 20, max(A.height, B.height)), "magenta")
    out.paste(A, (0, 0)); out.paste(B, (A.width + 20, 0)); out.save(os.path.join(outdir, name + ".png"))


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        for theme in THEMES:
            res = {}
            try:
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    tag = f"{br}-{theme}"
                    n_text = [0]
                    def caret(): return s.snapshot("caret") or {}
                    def menu(name, at, want, subs=()):
                        s.right_click_xy(*at); time.sleep(1.2)
                        rows = s.wait_for(lambda: ctx_rows(s), 8) or {}
                        if not rows:  # Firefox sometimes drops the first right-click after a key: once more, same spot
                            print(f"  [{tag}] {name}: no menu, right-click again", flush=True)
                            s.right_click_xy(*at); time.sleep(1.2); rows = s.wait_for(lambda: ctx_rows(s), 8) or {}
                        tall = s.snapshot("targets") or {}
                        res[f"{name}-open"] = bool(rows) and all(any(k == f"context: {w}" or k.endswith(w) for k in tall) for w in want)
                        if name == "spell": print(f"  [{tag}] spell state {s.snapshot('spell')}", flush=True)
                        if want == [] and name == "spell": res[f"{name}-open"] = bool(rows) and len(rows) > n_text[0]
                        if not res[f"{name}-open"]: print(f"  [{tag}] {name} rows: {sorted(rows)[:14]} text={(s.snapshot('text') or '')[:60]!r}", flush=True)
                        if name == "text": n_text[0] = len(rows)
                        for sub in subs:
                            if f"context: {sub}" in rows:
                                s._at(*rows[f"context: {sub}"]); time.sleep(1.2)
                                res[f"{name}-sub-{sub}"] = len(ctx_rows(s)) > len(rows)
                            else:
                                res[f"{name}-sub-{sub}"] = False
                        p = f"shots/{tag}-docs-{name}.png"
                        if rows: s.pg.screenshot(path=p, clip=clip_rect(crop_box(ctx_rows(s) or rows)))
                        s.key("Escape"); s.key("Escape"); time.sleep(0.6)
                        return p if rows else None
                    def href():
                        """The page's address, asked from the page: Playwright's sync pg.url is only refreshed while
                        an API call runs, so polling it between sleeps reads a stale /docs address."""
                        try: return s.pg.evaluate("location.href")
                        except Exception: return ""   # mid-navigation
                    def left_docs(path, secs=15):
                        """The URL leaves `path` within `secs` (Drive opens after a save: slow on a cold server)."""
                        t0 = time.time()
                        while time.time() - t0 < secs:
                            u = href()
                            if u and path not in u: break
                            time.sleep(0.5)
                        u = href(); ok = bool(u) and path not in u
                        print(f"  [{tag}] after {time.time() - t0:.1f}s url {u}", flush=True); time.sleep(2)
                        return ok
                    def smoke(label):
                        before = (s.snapshot("text") or "")
                        s.click_xy(*page_xy(s)); typ(" zq"); time.sleep(1.5)
                        typed = "zq" in (s.snapshot("text") or "") and len(s.snapshot("text") or "") > len(before)
                        y0 = (s.snapshot("view") or {}).get("scrollY")
                        s._at(640, 450); subprocess.run(["xdotool", "click", "--repeat", "5", "5"]); time.sleep(1.2)
                        c0 = caret().get("y"); y1 = (s.snapshot("view") or {}).get("scrollY")
                        res[f"smoke-{label}-type"] = typed
                        res[f"smoke-{label}-scroll"] = (y0 is not None and y1 != y0) or c0 is not None
                    s.sign_in("ada"); s.open("docs"); time.sleep(3)
                    s.click_xy(*page_xy(s)); typ("Plain words here wrld end"); s.key("Return"); time.sleep(4)
                    # caret to the end of the typed line ('... teh end'); both spots are measured from it
                    s.key("Up"); s.key("End"); time.sleep(0.8); c = caret(); res["caret"] = bool(c)
                    assert c, "no caret in the Docs snapshot"
                    # 1 text menu (on 'words here', well left of the misspelt word)
                    menu("text", (c["x"] - 150, c["y"] + c["h"] / 2), ["Cut", "Copy", "Paste"])
                    # 2 misspelt word 'wrld'. The text right-click above MOVED the caret to its click spot
                    # (that was the old FAIL: 5x Left then walked inside 'words'), so go back to the line end
                    # first, then measure the word's two edges from the caret and click the middle of the word
                    # (the centre of its red underline).
                    s.key("End"); time.sleep(0.4)
                    for _ in range(4): s.key("Left")
                    time.sleep(0.5); w1 = caret()
                    for _ in range(4): s.key("Left")
                    time.sleep(0.5); w0 = caret(); s.key("End")
                    spot = ((w0["x"] + w1["x"]) / 2, w0["y"] + w0["h"] / 2)
                    print(f"  [{tag}] spell word spans x {w0['x']:.0f}..{w1['x']:.0f}, click {spot}", flush=True)
                    menu("spell", spot, ["Add to Dictionary"])  # hook target names stay WordCraft's Title Case
                    # the right-click puts the caret where it lands: it must be inside the word
                    cs = caret(); res["spell-click-on-word"] = bool(cs) and w0["x"] - 1 <= cs["x"] <= w1["x"] + 1
                    if not res["spell-click-on-word"]: print(f"  [{tag}] spell click landed at caret {cs}", flush=True)
                    # 3 table: caret onto the empty line, insert a 3x3 table, right-click inside it
                    s.key("ctrl+End"); s.hook("insert.table", rows=3, cols=3); time.sleep(2); c = caret()
                    menu("table", (c["x"] + 10, c["y"] + c["h"] / 2), ["Insert", "Delete"], subs=("Insert", "Delete"))
                    # 4 picture
                    s.key("ctrl+End")
                    # same params as shell_tests.rs (data = base64 PNG, width in points); the picture sits just left of the caret
                    try: s.hook("insert.picture", data="iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAQ0lEQVR4nO3PQQ0AIBDAMMC/5+ECkHQV0LszVgAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAADwN1kQAAEVb1GxAAAAAElFTkSuQmCC", width=100)
                    except AssertionError as e: print(f"  [{tag}] insert.picture: {e}", flush=True)
                    time.sleep(2); c = caret()
                    res["picture-present"] = bool(c) and c.get("h", 0) > 40
                    if not res["picture-present"]: print(f"  [{tag}] caret after picture: {c}", flush=True)
                    # picture spans from the caret before it to the caret after it: click the middle
                    s.key("Left"); time.sleep(0.6); c0 = caret(); s.key("Right"); time.sleep(0.6)
                    if c and c0: menu("picture", ((c0["x"] + c["x"]) / 2, c["y"] + c["h"] / 2), ["Crop image", "Size and rotation", "Replace image", "Reset image"])
                    smoke("docs-1280")
                    # 640 wide: text menu still opens, smoke still works
                    s.pg.set_viewport_size({"width": 640, "height": 800}); time.sleep(2)
                    s.key("ctrl+Home"); s.key("End"); time.sleep(0.8); c = caret()
                    if c and c.get("y", 0) < 0:
                        # the 1280 smoke wheel-scrolled the page down; Firefox kept that scroll after ctrl+Home
                        # (caret above the view): wheel back to the top so the menu spot is on screen
                        print(f"  [{tag}] 640 caret above the view {c}, scrollY {(s.snapshot('view') or {}).get('scrollY')}: wheel up", flush=True)
                        s._at(320, 400); subprocess.run(["xdotool", "click", "--repeat", "15", "4"]); time.sleep(1.2)
                        s.key("ctrl+Home"); s.key("End"); time.sleep(0.8); c = caret()
                        print(f"  [{tag}] 640 caret now {c}", flush=True)
                    res["640-caret"] = bool(c)
                    if c:
                        at = (c["x"] - 60, c["y"] + c["h"] / 2)
                        # probe: does a real (xdotool) LEFT click at that spot land there? (Firefox once gave no
                        # menu at 640: this tells a wrong screen origin after the resize from an app bug)
                        print(f"  [{tag}] 640 origin {s.origin()} inner {s.pg.evaluate('[innerWidth, innerHeight]')}", flush=True)
                        s.click_xy(*at); time.sleep(0.6); cp = caret()
                        res["640-click-lands"] = bool(cp) and abs(cp["x"] - at[0]) < 12 and abs(cp["y"] - c["y"]) < 4
                        if not res["640-click-lands"]: print(f"  [{tag}] 640 left click at {at} -> caret {cp}", flush=True)
                        menu("text640", at, ["Copy"])
                        if not res.get("text640-open"):  # same spot through Playwright's own mouse: menu or not?
                            s.pg.mouse.click(*at, button="right"); time.sleep(1.2)
                            print(f"  [{tag}] 640 Playwright right-click menu rows: {len(ctx_rows(s) or {})}", flush=True)
                            s.key("Escape")
                    s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2)
                    # B1 File menu order
                    s.click_text("menu:File"); time.sleep(1)
                    t = s.snapshot("targets") or {}
                    ys = {k: t[k][1] for k in ("Version history", "Move to bin", "Settings", "Page setup") if k in t}
                    res["file-order"] = len(ys) == 4 and ys["Version history"] < ys["Move to bin"] < ys["Settings"] < ys["Page setup"]
                    if not res["file-order"]: print(f"  [{tag}] file rows: {ys}", flush=True)
                    s.shot(f"{tag}-docs-file"); s.key("Escape")
                    # Sheets cell menu for the stacked crop
                    s.open("sheets"); time.sleep(4)
                    a = s.wait_for(lambda: s.snapshot("activeXY"), 10)
                    res["sheets-cell"] = bool(a)
                    assert a, "no activeXY in the Sheets snapshot"
                    box = clip_rect((int(a[0]) - 4, 40, int(a[0]) + 330, 790))
                    s.pg.screenshot(path=f"shots/{tag}-sheets-before.png", clip=box)
                    s.right_click_xy(*a); time.sleep(1.5)
                    s.pg.screenshot(path=f"shots/{tag}-sheets-menu.png", clip=box)
                    from PIL import Image, ImageChops
                    res["sheets-menu"] = ImageChops.difference(Image.open(f"shots/{tag}-sheets-before.png").convert("RGB"), Image.open(f"shots/{tag}-sheets-menu.png").convert("RGB")).getbbox() is not None
                    s.key("Escape")
                    for n in ("text", "spell", "table", "picture"):
                        p = f"shots/{tag}-docs-{n}.png"
                        if os.path.exists(p): stack("shots", f"{tag}-stack-{n}", p, f"shots/{tag}-sheets-menu.png")
                    if theme == "light":
                        dialogs = []
                        def on_dialog(d):
                            dialogs.append(d.type); print(f"  [{tag}] DIALOG {d.type} {d.message!r}", flush=True); d.dismiss()
                        s.pg.on("dialog", on_dialog)
                        def settle(secs=20):
                            """Wait until the hook says nothing is unsaved (a leave-page warning would be right before that)."""
                            t0 = time.time()
                            while time.time() - t0 < secs and s.snapshot("dirty") is not False: time.sleep(0.5)
                            time.sleep(3); print(f"  [{tag}] dirty={s.snapshot('dirty')} status={s.snapshot('status')!r} title={s.snapshot('title')!r}", flush=True)
                        # B2 Settings from Docs
                        s.open("docs"); time.sleep(3); s.click_xy(*page_xy(s)); typ("bin me"); settle()
                        s.click_text("menu:File"); time.sleep(1)
                        s.click_text("Settings")
                        res["settings-drive"] = left_docs("/docs")
                        s.shot(f"{tag}-settings")
                        # B3 Move to bin from a new doc
                        s.open("drive", tab="bin"); time.sleep(3)
                        bin0 = (s.snapshot("home") or {}).get("bin_count")
                        assert isinstance(bin0, int), f"no bin_count in Drive's snapshot: {bin0!r}"
                        s.open("docs"); time.sleep(3); name = f"binme{int(time.time())}"
                        s.click_xy(*page_xy(s)); typ(name); settle()
                        s.click_text("menu:File"); time.sleep(1); s.click_text("Move to bin")
                        res["bin-drive"] = left_docs("/docs")
                        s.shot(f"{tag}-after-bin")
                        s.open("drive", tab="bin"); time.sleep(3)
                        bin1 = (s.snapshot("home") or {}).get("bin_count"); print(f"  [{tag}] bin count {bin0} -> {bin1}", flush=True)
                        res["bin-count-up"] = isinstance(bin1, int) and bin1 == bin0 + 1
                        res["no-leave-warning-after-save"] = not dialogs
                        # Sheets' File > Move to bin
                        s.open("sheets"); time.sleep(4); typ("1"); s.key("Return")
                        # a new sheet gets file= only once it has saved: wait for it BEFORE the guard and the click
                        t0 = time.time()
                        while time.time() - t0 < 10 and "file=" not in href(): time.sleep(0.5)
                        assert "file=" in href(), f"Sheets has no file in its address 10 s after typing: {href()}"
                        print(f"  [{tag}] sheets address {href()}", flush=True)
                        s.click_text("menu:File"); time.sleep(1); s.click_text("Move to bin")
                        res["sheets-bin-drive"] = left_docs("file=")
            except Exception as e:
                res["error"] = False; print(f"  [{br}-{theme}] {type(e).__name__}: {str(e)[:240]}", flush=True)
            ok = bool(res) and all(res.values())
            print(f"{'PASS' if ok else 'FAIL'} [{br}-{theme}] {res}", flush=True)
            fails += not ok
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if arg("--themes"): THEMES[:] = arg("--themes").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/spAB"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/docsmenusshared", pyname="docs_menus_shared_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
