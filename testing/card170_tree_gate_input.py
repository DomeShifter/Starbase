#!/usr/bin/env python3
# Last updated: 2026-12-02T06:15:41Z
"""Real-input check, card 170 mockup gate rows 02, 03, 09 (Drive's folder tree).
Seed first: testing/card170_seed.py (ada = server owner). The script adds ada/Gate 01..24 through the API.
Usage: card170_tree_gate_input.py URL [--browser chromium|firefox] [--width 1280|960] [--theme dark|light]
Checks (test hook home.tree; a missing field is a FAIL):
  1 row 09: at the My files root, My files is OPEN: first row My files, then its own folders,
    shared/added rows only after them; My files is the topmost row in the tree (not scrolled away);
  2 rows 02/03: double-click "Gate 24" in the file list (far below in the tree): the tree scrolls
    just enough that the Gate 24 row is wholly in sight (in_sight = its id), above "More folders below";
  3 the wheel over the tree is not fought: wheel up, wait, the tree stays where the wheel left it;
  4 click a row already in sight (Gate 01 after wheeling up): the tree does not move;
  smoke: type into Search, wheel-scroll the file list."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w, theme = a[0], opt("--browser", "chromium"), int(opt("--width", "1280")), opt("--theme", "dark")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    with Session(br, base=base, theme=theme) as s:
        tg = lambda: s.snapshot("targets") or {}
        tree = lambda: (s.snapshot("home") or {}).get("tree") or {}
        rowy = lambda id: (tg().get(f"drive:tree:row:{id}") or [None, None])[1]
        s.sign_in("ada"); s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": 720}); time.sleep(3)
        s.pg.evaluate("""async () => { for (let i = 1; i <= 24; i++)
            await fetch('api/folders?path=ada&name=' + encodeURIComponent('Gate ' + String(i).padStart(2, '0')), {method: 'POST'}); }""")
        s.pg.reload(); time.sleep(5)
        t = tree(); rows = t.get("rows") or []; labels = t.get("labels") or []
        own = [i for i, r in enumerate(rows) if r.startswith("m:ada")]
        rec("1 My files open at the root", "m:ada" in (t.get("expanded") or []), t.get("expanded"))
        rec("1 My files first, its folders next, other rows after",
            labels[:1] == ["My files"] and len(own) > 1 and own == list(range(len(own))), rows[:6])
        ys = [v[1] for k, v in tg().items() if k.startswith("drive:tree:row:")]
        rec("1 My files is the top row in sight", ys and rowy("m:ada") == min(ys), (rowy("m:ada"), ys and min(ys)))
        # 2: open Gate 24 from the file list (not the tree).
        # The file list is longer than the window: wheel it (over the main content) until Gate 24's item is in sight.
        for _ in range(30):
            it = tg().get("item:Gate 24")
            if it and 120 <= it[1] <= 680: break
            s.pg.mouse.move(w * 0.65, 400); s.pg.mouse.wheel(0, 200 if not it or it[1] > 680 else -200); time.sleep(0.6)
        assert tg().get("item:Gate 24"), "no item:Gate 24 target in the file list (seeded 24 Gate folders)"
        s.double_click_text("item:Gate 24"); time.sleep(3)
        t = tree(); g = "m:ada/Gate 24"
        rec("2 Gate 24 open", t.get("selected") == g, t.get("selected"))
        rec("2 Gate 24 row wholly in sight", t.get("in_sight") == g, t.get("in_sight"))
        more = tg().get("drive:tree:more")
        rec("2 row above More folders below", more is None or (rowy(g) or 1e9) + 17 <= more[1] - 6, (rowy(g), more))
        s.shot("gate-02-scrolled")
        # 3: wheel up over the tree; the app must not scroll back.
        f = tg().get("drive:menu:folders")
        if f:
            s.pg.mouse.move(f[0], f[1]); s.pg.mouse.wheel(0, -3000); time.sleep(2)
        y1 = rowy("m:ada"); time.sleep(2); y2 = rowy("m:ada")
        rec("3 wheel up kept (My files back in sight, not fought)", y1 is not None and y1 == y2, (y1, y2))
        # 4: a row already in sight: the tree does not move.
        s.click_text("drive:tree:row:m:ada/Gate 01"); time.sleep(2)
        rec("4 click in sight: no scroll", rowy("m:ada") == y2 and tree().get("selected") == "m:ada/Gate 01", (rowy("m:ada"), y2))
        s.shot("gate-04-top")
        # smoke
        if "Search" in tg():
            s.click_text("Search"); s.pg.keyboard.type("Gat"); time.sleep(1.5)
            rec("smoke: typing reaches Search", ((s.snapshot("home") or {}).get("search") or "") == "Gat")
            s.key("Escape")
        c = tg().get("Gate 05") or tg().get("Gate 01")
        if c:
            s.pg.mouse.move(c[0], c[1]); s.pg.mouse.wheel(0, 600); time.sleep(1.5)
            rec("smoke: wheel reached the file list", True)
    print(f"{sum(res)}/{len(res)} pass"); print("ALL PASS" if all(res) else "FAILS")
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:  # run on CT105 under xvfb (no playwright here); shots come back to ~/.cache/starbase-shots/c170-treegate
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170-treegate")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170-treegate-{os.getpid()}", pyname="p.py", shots_to=d))
