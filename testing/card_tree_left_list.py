#!/usr/bin/env python3
# Last updated: 2026-12-01T09:22:31Z
"""Real-input check, card tree left-list layout (mockup A, ~/.cache/mockups/tree/img/card-tree-A-*).
Seed first (pictures in a folder, so the grid scrolls; ~/.cache/starbase-venv has Pillow):
  ~/.cache/starbase-venv/bin/python -I testing/seed.py --url <URL> --password adapassword --set dates --folder Holidays
Run: card_tree_left_list.py http://<host>:<port> --browser chromium|firefox --app photos|drive [--width 1280|960|640] [--theme dark|light]
Checks (hook target centres, never guessed):
  1280/960: the folder rows sit in the LEFT list (x < 300), BELOW the pages and the divider; Find a folder above them;
            no second tree column in the content; title block: crumbs above the title, chip under the title;
            1280 = switch + Share on the chip's row, Share right of the switch; 960 = switch on its own row under the chip.
  640: no left list; Menu opens a drawer with the pages on top and folders below; Share is the icon button.
  Photos: Duplicates is NOT in the left list but in the ⋮ (photos:more) menu; Upload is still where it was (photos:upload).
  Smoke: click a tree row, type in Find a folder, wheel-scroll the content."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, app = a[0], opt("--browser", "chromium"), opt("--app", "photos")
    w, theme = int(opt("--width", "1280")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        if app == "photos":
            tree = lambda: ((s.snapshot("home.photos") or {}).get("tree") or {}).get("tree") or {}
        else:
            tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(2)
        if app == "photos":
            s.hook("home:photos", on=True); time.sleep(2.5); s.hook("home:photos:enable"); time.sleep(5)
        p = app
        if w < 760:
            rec("no left list rows before Menu", not any(k.startswith(f"{p}:tree:row:") for k in tg()))
            s.click_text(f"{p}:menu"); time.sleep(2)
        t = tg()
        rows = [k for k in t if k.startswith(f"{p}:tree:row:")]
        rec("tree rows shown", len(rows) > 0, rows[:4])
        if not rows: print("RESULT FAIL"); sys.exit(1)
        find = t.get(f"{p}:tree:find")
        lib = t.get("Library") if app == "photos" else None
        rec("rows in the left list (x < 300)", all(t[r][0] < 300 for r in rows), [t[r] for r in rows[:3]])
        rec("Find a folder above the rows", bool(find) and all(find[1] < t[r][1] for r in rows), find)
        if lib: rec("pages above the folders", lib[1] < find[1], (lib, find))
        if app == "photos":
            rec("Duplicates not in the left list", "Duplicates" not in t)
        s.shot(f"{app}-{br}-{w}-1-list")
        # Open the folder with the most pictures (seeded): the title block appears in the content card.
        counts = tree().get("counts") or {}
        if not any(k.startswith(f"{p}:tree:row:") and k.endswith("Holidays") for k in tg()):
            s.click_text(f"{p}:tree:find"); s.pg.keyboard.type("Holidays", delay=30); time.sleep(1.5)
        best = next((k for k in tg() if k.startswith(f"{p}:tree:row:") and k.endswith("Holidays")), None)
        rec("seeded folder Holidays has a row and a count", bool(best) and any(k.endswith("Holidays") and v > 0 for k, v in counts.items()), counts)
        if not best: print("RESULT FAIL"); sys.exit(1)
        if app == "photos": rec("Counts include subfolders note", "Counts include subfolders" in str(s.pg.content()) or f"{p}:tree:note" in tg())
        target = best
        s.click_text(target); time.sleep(4)
        if w < 760 and f"{p}:menu:close" in tg(): s.click_text(f"{p}:menu:close"); time.sleep(1.5)
        t = tg()
        title, chip = t.get(f"{p}:head:title"), t.get(f"{p}:head:chip")
        this, share = t.get(f"{p}:scope:this"), t.get(f"{p}:share")
        rec("title + chip shown", bool(title and chip), (title, chip))
        if title and chip: rec("chip under the title", chip[1] > title[1])
        if title and title[0] < 300 and w >= 760: rec("title is in the content, not the left list", False, title)
        if this and chip:
            same = abs(this[1] - chip[1]) < 8
            rec("switch on the chip's row at 1280 / own row below 1100", same == (w >= 1100), (this, chip))
        if share and this: rec("Share right of the switch", share[0] > this[0] and abs(share[1] - this[1]) < 8, (share, this))
        s.shot(f"{app}-{br}-{w}-2-folder")
        if app == "photos" and title:
            cl = (s.snapshot("home.photos") or {}).get("countLines") or []
            rec("count on the chip row (one line, from the title block)", len(cl) == 1 and "picture" in cl[0], cl)
        if app == "photos" and w >= 760:
            rec("Upload still shown", "photos:upload" in tg())
            s.click_text("photos:more"); time.sleep(1.5)
            rec("Duplicates in the ⋮ menu", s.pg.get_by_text("Duplicates").count() > 0 or "Duplicates" in str(s.snapshot()))
            s.pg.keyboard.press("Escape"); time.sleep(1)
        # Smoke: type in Find a folder, wheel-scroll the content.
        if w < 760: s.click_text(f"{p}:menu"); time.sleep(2)
        s.click_text(f"{p}:tree:find"); s.pg.keyboard.type("zz-no-such", delay=30); time.sleep(1.5)
        rec("typing in Find a folder filters", len(tree().get("rows") or []) < len(rows) or not any(k.startswith(f"{p}:tree:row:") for k in tg()))
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        if w < 760 and f"{p}:menu:close" in tg(): s.click_text(f"{p}:menu:close"); time.sleep(1.5)
        b0 = {k: v[1] for k, v in tg().items() if v[0] > w * 0.3 and v[1] > 200}
        s.pg.mouse.move(w * 0.7, 500); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
        b1 = tg()
        rec("wheel scrolls the content", any(k in b1 and b1[k][1] != y for k, y in b0.items()) or any(k not in b1 for k in b0), len(b0))
        # A server folder, when the box has one: it opens like any other.
        if w < 760: s.click_text(f"{p}:menu"); time.sleep(2)
        server = next((k for k in tg() if k.startswith(f"{p}:tree:row:") and ("starbase-mounts" in k or ":x:" in k)), None)
        if server:
            s.click_text(server); time.sleep(4)
            rec("server folder opens with the title block", f"{p}:head:title" in tg(), server)
        else:
            print("NOTE no server folder on this box", flush=True)
        if w < 760 and f"{p}:menu:close" in tg(): s.click_text(f"{p}:menu:close"); time.sleep(1.5)
        s.shot(f"{app}-{br}-{w}-3-end")
    print("RESULT", "PASS" if res and all(res) else "FAIL"); sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/card-tree-left", shots_to=os.path.expanduser("~/.cache/starbase-shots/tre")))
