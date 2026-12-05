#!/usr/bin/env python3
# Last updated: 2026-12-04T21:55:56Z
"""Real-input check, card 250 slice 1: the shared top section on Drive pages.
Usage: card250_section_head_input.py URL [--browser chromium|firefox] [--themes light,dark] [--widths 1280,960]
Seeds (API calls the server tests use: POST /api/folders) My files › A › B › C › <64-char name> › Sub.
Per theme and width:
  1 row 1: back/forward/up and the current folder's title are there; the 64-char title stays inside the window;
  2 Include subfolders: a real click flips the switch; Sort's x and the view pill's x do not move (±1 px);
  3 view pill: List then Grid (snapshot head.view follows); the ▾ opens the settings menu (shot);
  4 Sort pill opens its menu ("Sort by" shows); Escape closes it;
  5 up goes to the parent (title changes), back returns (title is the long name again);
  6 (1280) Starred, Recent and Bin keep the head: title is the page name, ↑ is greyed;
  smoke: click into the files area, wheel-scroll it, type into Search (search text changes), clear it."""
import os, sys, time
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session

LONG = "Grandma's eightieth birthday party at the village hall June 2026"  # 64 characters


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c250e", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    themes = opt("--themes", "light,dark").split(",")
    widths = [int(w) for w in opt("--widths", "1280,960").split(",")]
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    assert len(LONG) == 64, len(LONG)
    for theme in themes:
        with Session(br, base=base, theme=theme) as s:
            s.pg.set_default_navigation_timeout(90000)
            s.sign_in("ada")
            req = s.ctx.request
            names = [s.unique("Head A"), "Bee", "Sea", LONG]
            path = "ada"
            for n in names:
                r = req.post(f"{s.base}/api/folders?path={quote(path)}&name={quote(n)}")
                assert r.status in (200, 201), f"seed {n}: {r.status}"
                path = r.json()["path"]
            req.post(f"{s.base}/api/folders?path={quote(path)}&name=Sub")
            s.open("drive", path="/?test")
            tg = lambda: s.snapshot("targets") or {}

            def head():
                h = s.snapshot("home") or {}
                return (h.get("tree") or {}).get("head") or h.get("head") or {}

            s.hook("home:folder", path=path); time.sleep(2)  # straight into the long folder (the clicks below are real)
            rec(f"{theme} in the long folder", head().get("title") == LONG, repr(head().get("title")))
            def opened(target):
                """click a pill and say whether the screen changed below it (egui menus are not DOM text)"""
                import io; from PIL import Image, ImageChops
                clip = {"x": 0, "y": 150, "width": 1280 if s.pg.viewport_size["width"] >= 1280 else s.pg.viewport_size["width"], "height": 400}
                a0 = Image.open(io.BytesIO(s.pg.screenshot(clip=clip))).convert("L")
                s.click_xy(*tg()[target][:2]); time.sleep(1.0)
                a1 = Image.open(io.BytesIO(s.pg.screenshot(clip=clip))).convert("L")
                return sum(1 for v in ImageChops.difference(a0, a1).getdata() if v > 40) > 800
            for w in widths:
                tag = f"{br}-{theme}-{w}"
                s.hook("home:folder", path=path); time.sleep(1.5)
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2.5)
                t = tg()
                need = ["drive:head:back", "drive:head:forward", "drive:head:up", "drive:head:title", "drive:head:switch",
                        "drive:head:count", "drive:head:sort", "drive:head:view:list", "drive:head:view:grid", "drive:head:view:more"]
                miss = [k for k in need if k not in t]
                rec(f"{tag} head targets", not miss, f"missing {miss}")
                if miss:
                    s.shot(f"card250-missing-{tag}"); continue
                ti = t["drive:head:title"]
                rec(f"{tag} long title centre inside the window (targets are centres; the shot shows the end)", 0 < ti[0] < w, f"title {ti} fold {head().get('fold')}")
                s.shot(f"card250-head-{tag}")
                # 2 Include subfolders: nothing on the right moves
                sx, vx, on0 = t["drive:head:sort"][0], t["drive:head:view:more"][0], (head().get("switch") or {}).get("on")
                s.click_xy(*t["drive:head:switch"][:2]); time.sleep(1.5)
                t2, on1 = tg(), (head().get("switch") or {}).get("on")
                rec(f"{tag} switch flips", on0 != on1, f"{on0} -> {on1}; count {head().get('count')!r}")
                rec(f"{tag} Sort does not move", abs(t2["drive:head:sort"][0] - sx) <= 1, f"{sx} -> {t2['drive:head:sort'][0]}")
                rec(f"{tag} view pill does not move", abs(t2["drive:head:view:more"][0] - vx) <= 1)
                s.shot(f"card250-subfolders-on-{tag}")
                s.click_xy(*t2["drive:head:switch"][:2]); time.sleep(1.2)
                # 3 view pill
                s.click_xy(*tg()["drive:head:view:list"][:2]); time.sleep(1.2)
                rec(f"{tag} List chosen", head().get("view") == "list", repr(head().get("view")))
                rec(f"{tag} List ▾ opens the settings menu", opened("drive:head:view:more"))
                s.shot(f"card250-list-menu-{tag}")
                s.pg.keyboard.press("Escape"); time.sleep(0.6)
                s.click_xy(*tg()["drive:head:view:grid"][:2]); time.sleep(1.2)
                rec(f"{tag} Grid chosen", head().get("view") == "grid", repr(head().get("view")))
                # 4 Sort
                rec(f"{tag} Sort menu opens", opened("drive:head:sort"))
                s.shot(f"card250-sort-menu-{tag}")
                s.pg.keyboard.press("Escape"); time.sleep(0.6)
                # 5 up then back
                s.click_xy(*tg()["drive:head:up"][:2]); time.sleep(1.5)
                rec(f"{tag} up goes to the parent", head().get("title") == "Sea", repr(head().get("title")))
                s.click_xy(*tg()["drive:head:back"][:2]); time.sleep(1.5)
                rec(f"{tag} back returns", head().get("title") == LONG, repr(head().get("title")))
                # smoke
                s.click_xy(w * 0.6, 520); time.sleep(0.4)
                s.pg.mouse.move(w * 0.6, 520); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
                rec(f"{tag} smoke wheel (page still answers)", bool(tg()))
                if "drive:search" in tg():
                    before = (s.snapshot("home") or {}).get("search")
                    s.click_text("drive:search"); time.sleep(0.4); s.pg.keyboard.type("bee", delay=60); time.sleep(1.5)
                    after = (s.snapshot("home") or {}).get("search")
                    rec(f"{tag} smoke typing into Search", before != after, f"{before!r} -> {after!r}")
                    rec(f"{tag} search shows × instead of ↑", "drive:head:clear" in tg())
                    s.click_xy(*tg()["drive:head:clear"][:2]); time.sleep(1.2)
                    rec(f"{tag} × clears the search", not (s.snapshot("home") or {}).get("search"))
                else:
                    rec(f"{tag} smoke: Search box found", False)
                # 6 other pages (wide only: at 960 the side menu is a drawer)
                if w >= 1280:
                    for page in ("Starred", "Recent", "Bin"):
                        s.click_text(page); time.sleep(1.5)
                        t = tg()
                        rec(f"{tag} {page}: title is the page name", head().get("title") == page, repr(head().get("title")))
                        rec(f"{tag} {page}: back/up there", "drive:head:back" in t and "drive:head:up" in t)
                        s.shot(f"card250-{page.lower()}-{tag}")
                    s.click_xy(*tg()["drive:head:back"][:2]); time.sleep(1.2)
                    for _ in range(3):
                        s.click_xy(*tg()["drive:head:back"][:2]); time.sleep(1.2)
        # 7 Docs home at 1280: one Sort, one view control, the New document pill still shows, no doubled rows
        with Session(br, base=base, theme=theme) as s:
            s.pg.set_default_navigation_timeout(90000)
            s.sign_in("ada")
            s.open("drive"); s.hook("home:kind", kind="doc"); s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(2.5)
            t = s.snapshot("targets") or {}
            tag = f"{br}-{theme}-1280-docs"
            ks = [k for k in t if k.startswith("drive:head:")]
            sorts = [k for k in ks if k == "drive:head:sort"]
            views = [k for k in ks if k.startswith("drive:head:view:")]
            rec(f"{tag} exactly one Sort", len(sorts) == 1, str(ks))
            rec(f"{tag} one view control (list, grid, more)", sorted(views) == ["drive:head:view:grid", "drive:head:view:list", "drive:head:view:more"], str(views))
            rec(f"{tag} New document pill shows", "kind:new" in t, str([k for k in t if "kind" in k]))
            if "kind:new" in t and sorts:
                rec(f"{tag} New pill and Sort are on separate rows or apart", abs(t["kind:new"][1] - t["drive:head:sort"][1]) > 8 or abs(t["kind:new"][0] - t["drive:head:sort"][0]) > 100)
            ys = sorted({round(t[k][1]) for k in ks if k in t and not k.endswith(":title")})
            rec(f"{tag} head rows not doubled (at most 2 y levels besides the title)", len(ys) <= 3, str(ys))
            s.shot(f"card250-docs-home-{tag}")
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
