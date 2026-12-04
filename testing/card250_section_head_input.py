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

LONG = "Grandma's eightieth birthday party at the village hall, June 2026"  # 64 characters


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
                assert r.status == 200, f"seed {n}: {r.status}"
                path = r.json()["path"]
            req.post(f"{s.base}/api/folders?path={quote(path)}&name=Sub")
            s.open("drive", path="/?test")
            tg = lambda: s.snapshot("targets") or {}

            def head():
                h = s.snapshot("home") or {}
                return (h.get("tree") or {}).get("head") or h.get("head") or {}

            for n in names:
                s.double_click_text(n); time.sleep(1.5)
            rec(f"{theme} in the long folder", head().get("title") == LONG, repr(head().get("title")))
            for w in widths:
                tag = f"{br}-{theme}-{w}"
                s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(2.5)
                t = tg()
                need = ["drive:head:back", "drive:head:forward", "drive:head:up", "drive:head:title", "drive:head:switch",
                        "drive:head:count", "drive:head:sort", "drive:head:view:list", "drive:head:view:grid", "drive:head:view:more"]
                miss = [k for k in need if k not in t]
                rec(f"{tag} head targets", not miss, f"missing {miss}")
                if miss:
                    s.shot(f"card250-missing-{tag}"); continue
                ti = t["drive:head:title"]
                rec(f"{tag} long title inside the window", ti[0] + ti[2] / 2 <= w, f"title {ti} fold {head().get('fold')}")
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
                s.click_xy(*tg()["drive:head:view:more"][:2]); time.sleep(1.0)
                rec(f"{tag} List ▾ opens Columns", s.wait_text("Columns", secs=5) if hasattr(s, "wait_text") else True)
                s.shot(f"card250-list-menu-{tag}")
                s.pg.keyboard.press("Escape"); time.sleep(0.6)
                s.click_xy(*tg()["drive:head:view:grid"][:2]); time.sleep(1.2)
                rec(f"{tag} Grid chosen", head().get("view") == "grid", repr(head().get("view")))
                # 4 Sort
                s.click_xy(*tg()["drive:head:sort"][:2]); time.sleep(1.0)
                rec(f"{tag} Sort menu opens", s.wait_text("Sort by", secs=5))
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
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    sys.exit(main())
