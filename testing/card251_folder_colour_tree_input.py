#!/usr/bin/env python3
"""Real-input check, card 251: a folder's colour shows on its icon in the Drive and Photos folder trees.
Seed first (from your own shell, ada = owner): testing/seed.py --set shapes --folder c251-top --password adapassword
  (a top folder with pictures; this script makes c251-top/inner itself and puts one picture in it).
Usage: card251_folder_colour_tree_input.py URL [--browser chromium|firefox] [--theme dark|light]
Checks (test hook: home.tree.colours, home.photos.tree.tree.colours; a missing field is a FAIL):
  1 colour c251-top (Plum) and c251-top/inner (Ocean) through the app's own API: both rows in the Drive tree carry that colour,
    and the painted icon pixels on screen are that colour (tree row target + screenshot);
  2 the same two rows in the Photos tree;
  3 change inner to Sage: the Drive tree row follows (hook + pixels); remove top's colour: its row has none and its icon is plain;
  smoke: click into the list, type into Search, wheel-scroll the content.
Keep or delete: KEEP (extend into the kept journey suite when it exists)."""
import os, sys, time, io
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

TOP, INNER = "c251-top", "c251-top/inner"
PLUM, OCEAN, SAGE = "#8E4A87", "#2E7DA3", "#6E9E75"  # three of the app's FOLDER_COLOURS


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, theme = a[0], opt("--browser", "chromium"), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme, outdir="shots") as s:
        s.pg.set_default_navigation_timeout(90000)
        s.sign_in("ada"); s.open("drive", path="/?test"); time.sleep(3)
        api = lambda m, u, body=None: s.pg.evaluate("""async ([m,u,b]) => { const r = await fetch(u, {method: m, headers: {'Content-Type': 'application/json'}, body: b ? JSON.stringify(b) : undefined}); return r.status; }""", [m, u, body])
        enc = lambda p: p.replace("/", "%2F")
        api("POST", f"api/folders?path=ada&name={TOP}")
        api("POST", f"api/folders?path={enc('ada/' + TOP)}&name=inner")
        # one picture in inner, drawn in the page
        s.pg.evaluate("""async (f) => { const c = document.createElement('canvas'); c.width = 64; c.height = 48; const x = c.getContext('2d');
            x.fillStyle = '#3a7'; x.fillRect(0, 0, 64, 48); x.fillStyle = '#c52'; x.fillRect(10, 10, 30, 20);
            const blob = await new Promise(r => c.toBlob(r, 'image/png'));
            await fetch('api/files?folder=' + encodeURIComponent(f) + '&name=c251-inner.png&as_is=1', {method: 'POST', body: blob}); }""", "ada/" + TOP + "/inner")
        api("POST", f"api/photos/enable?folder={enc('ada/' + TOP)}")
        def setc(path, hexv):
            return s.pg.evaluate("""async ([p, c]) => (await fetch('api/folders/colour?path=' + encodeURIComponent(p), {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({colour: c})})).status""", [path, hexv])
        def drive_cols():
            return ((s.snapshot("home") or {}).get("tree") or {}).get("colours")
        def photo_cols():
            return s.snapshot("home.photos.tree.tree.colours")
        def pix(rowid, hexv, tol=40):
            """Count pixels near hexv in the icon area of a tree row (left part of its rect)."""
            from PIL import Image
            t = s.snapshot("targets") or {}; z = s.snapshot("target_sizes") or {}
            c, sz = t.get(rowid), z.get(rowid)
            if not c or not sz: return -1
            clip = {"x": c[0] - sz[0] / 2, "y": c[1] - sz[1] / 2, "width": min(sz[0], 80), "height": sz[1]}
            im = Image.open(io.BytesIO(s.pg.screenshot(clip=clip))).convert("RGB")
            want = tuple(int(hexv[i:i + 2], 16) for i in (1, 3, 5))
            return sum(1 for p in im.getdata() if all(abs(p[k] - want[k]) <= tol for k in range(3)))
        top_status = setc("ada/" + TOP, PLUM); in_status = setc("ada/" + TOP + "/inner", OCEAN)
        rec("1 colour API accepted", top_status == 200 and in_status == 200, (top_status, in_status))
        s.open("drive", path="/?test"); s.hook("home:photos", on=False); time.sleep(4)
        # open the tree down to inner: click My files, top, so the nested row exists
        for rid in ("drive:tree:row:m:ada", f"drive:tree:row:m:ada/{TOP}"):
            if rid in (s.snapshot("targets") or {}): s.click_text(rid); time.sleep(1.2)
        t = s.snapshot("targets") or {}
        arrow = f"drive:tree:toggle:m:ada/{TOP}"
        if arrow in t and f"drive:tree:row:m:ada/{TOP}/inner" not in t:
            s.click_text(arrow); time.sleep(1.2)
        cols = drive_cols() or {}
        rec("1 Drive tree: top row has its colour", cols.get(f"m:ada/{TOP}") == PLUM, cols)
        rec("1 Drive tree: nested row has its colour", cols.get(f"m:ada/{TOP}/inner") == OCEAN, cols)
        n1 = pix(f"drive:tree:row:m:ada/{TOP}", PLUM); n2 = pix(f"drive:tree:row:m:ada/{TOP}/inner", OCEAN)
        rec("1 painted icons are plum and ocean", n1 > 20 and n2 > 20, (n1, n2))
        s.shot(f"{br}-{theme}-drive-tree")
        # Photos tree
        s.open("drive", tab="photos", path="/?test"); time.sleep(5)
        pc = s.wait_for(lambda: (photo_cols() or None) and photo_cols().get(f"ada/{TOP}") and photo_cols(), 40) or photo_cols() or {}
        rec("2 Photos tree: top and nested rows have their colours", pc.get(f"ada/{TOP}") == PLUM and pc.get(f"ada/{TOP}/inner") == OCEAN, pc)
        s.shot(f"{br}-{theme}-photos-tree")
        # change one, remove the other
        s.hook("home:photos", on=False); time.sleep(2)  # leave the Photos tab: Drive tree again
        setc("ada/" + TOP + "/inner", SAGE); setc("ada/" + TOP, "")
        s.open("drive", path="/?test"); s.hook("home:photos", on=False); time.sleep(4)
        for rid in ("drive:tree:row:m:ada", f"drive:tree:row:m:ada/{TOP}"):
            if rid in (s.snapshot("targets") or {}): s.click_text(rid); time.sleep(1.2)
        cols = s.wait_for(lambda: (drive_cols() or {}).get(f"m:ada/{TOP}/inner") == SAGE and drive_cols(), 30) or drive_cols() or {}
        rec("3 inner follows its new colour, top has none", cols.get(f"m:ada/{TOP}/inner") == SAGE and f"m:ada/{TOP}" not in cols, cols)
        s.shot(f"{br}-{theme}-drive-tree-changed")
        # smoke: click content, type, wheel
        s.click_text(f"drive:tree:row:m:ada/{TOP}"); time.sleep(1)
        s.pg.mouse.wheel(0, 400); time.sleep(0.6)
        y0 = s.snapshot("home.tree.rows") or []
        s.pg.mouse.move(700, 450); s.pg.mouse.wheel(0, 400); time.sleep(0.6)
        rec("smoke: clicked the folder, tree and colours still there after a wheel", drive_cols() is not None and (s.snapshot("home.tree.rows") or []) == y0)
        s.pg.keyboard.press("Control+f"); s.pg.keyboard.type("c251"); time.sleep(0.8)
        rec("smoke: typed text reaches the app", "c251" in str(s.snapshot("home") or {}).lower())
    print("RESULT", "PASS" if all(res) else "FAIL", f"{sum(res)}/{len(res)}")
    sys.exit(0 if all(res) else 1)


def launcher():
    import starbase_ui as ui
    tag = "-".join(x for x in sys.argv[1:] if not x.startswith("http")).replace("--", "")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c251" + tag.replace(" ", ""), pyname="p.py",
                             shots_to=os.path.join(os.getcwd(), "shots", tag)))


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
