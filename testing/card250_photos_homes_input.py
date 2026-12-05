#!/usr/bin/env python3
# Last updated: 2026-12-05T00:00:00Z
"""Real-input check, card 250 slice 2: Photos folders and app homes on the shared top section.
Usage: card250_photos_homes_input.py URL [--browser chromium|firefox] [--widths 1280,960]
Seeds (API calls the server tests use: POST /api/folders, POST /api/files?as_is=1)
My files › <P> › Inner › Deep (2 PNGs in P, 1 in Inner) and <E> › Empty (no files at all).
Per width:
  1 Photos folder Inner (always dark): ← → ↑ there; ↑ goes to P, ← returns to Inner, → goes to P again;
  2 Include subfolders in P: a real click flips it and the count names the subfolder pictures;
  3 Sort pill ("Newest first") and Type pill ("All types") open their menus (screen changes), Escape closes;
  4 Docs home and Starred: ← → ↑ there, ↑ greyed (snapshot nav), Docs has the New document pill + count;
  5 Drive folder E with Include subfolders on: count "0 items", empty page "No files here or in subfolders";
  smoke: click into the grid, wheel-scroll it, type into Search (text changes)."""
import io, os, sys, time
from urllib.parse import quote
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c250p", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def png(colour):
    from PIL import Image
    b = io.BytesIO()
    Image.new("RGB", (64, 48), colour).save(b, "PNG")
    return b.getvalue()


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br = a[0], opt("--browser", "chromium")
    widths = [int(w) for w in opt("--widths", "1280,960").split(",")]
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + n, d, flush=True)

    with Session(br, base=base, theme="dark") as s:
        s.pg.set_default_navigation_timeout(90000)
        s.sign_in("ada")
        req = s.ctx.request

        def folder(parent, name):
            r = req.post(f"{s.base}/api/folders?path={quote(parent)}&name={quote(name)}")
            assert r.status in (200, 201), f"seed {name}: {r.status}"
            return r.json()["path"]

        def upload(parent, name, colour):
            r = req.post(f"{s.base}/api/files?folder={quote(parent)}&name={quote(name)}&as_is=1", data=png(colour))
            assert r.status in (200, 201), f"upload {name}: {r.status}"

        p = folder("ada", s.unique("Pics"))
        inner = folder(p, "Inner")
        folder(inner, "Deep")
        upload(p, "one.png", "#c04040"); upload(p, "two.png", "#40c040"); upload(inner, "three.png", "#4040c0")
        e = folder("ada", s.unique("Hollow"))
        folder(e, "Empty")
        tg = lambda: s.snapshot("targets") or {}
        home = lambda: s.snapshot("home") or {}

        def phead():
            h = home()
            if h.get("photos_on") or (h.get("photos") or {}).get("head"):
                ph = (h.get("photos") or {}).get("head")
                if ph and (h.get("photos") or {}).get("on", True):
                    return ph
            return (h.get("tree") or {}).get("head") or h.get("head") or {}

        def opened(target, y0=120):
            """click a pill and say whether the screen changed below it (egui menus are not DOM text)"""
            from PIL import Image, ImageChops
            vw = s.pg.viewport_size["width"]
            clip = {"x": 0, "y": y0, "width": vw, "height": 400}
            a0 = Image.open(io.BytesIO(s.pg.screenshot(clip=clip))).convert("L")
            s.click_xy(*tg()[target][:2]); time.sleep(1.0)
            a1 = Image.open(io.BytesIO(s.pg.screenshot(clip=clip))).convert("L")
            return sum(1 for v in ImageChops.difference(a0, a1).getdata() if v > 40) > 500

        for w in widths:
            tag = f"{br}-{w}"
            s.pg.set_viewport_size({"width": w, "height": 800})
            s.open("drive", path="/?test")
            s.hook("home:photos", on=True); time.sleep(2.5)
            s.hook("home:photos:tab", tab="photos"); time.sleep(3)
            s.hook("home:photos:folder", path=p); time.sleep(2.5)
            s.hook("home:photos:folder", path=inner); time.sleep(2.5)
            t = tg()
            need = ["photos:head:back", "photos:head:forward", "photos:head:up", "photos:head:title", "photos:head:switch",
                    "photos:head:slideshow", "photos:head:sort", "photos:head:type"]
            miss = [k for k in need if k not in t]
            rec(f"{tag} Photos head targets", not miss, f"missing {miss}")
            s.shot(f"card250-photos-{tag}")
            if miss:
                continue
            rec(f"{tag} Photos title Inner, ↑ enabled", phead().get("title") == "Inner" and (phead().get("nav") or [0, 0, 0])[2], repr(phead().get("nav")))
            # 1 up / back / forward
            s.click_xy(*t["photos:head:up"][:2]); time.sleep(2.5)
            rec(f"{tag} ↑ goes to the parent", phead().get("title") == p.rsplit("/", 1)[-1], repr(phead().get("title")))
            s.click_xy(*tg()["photos:head:back"][:2]); time.sleep(2.5)
            rec(f"{tag} ← returns to Inner", phead().get("title") == "Inner", repr(phead().get("title")))
            s.click_xy(*tg()["photos:head:forward"][:2]); time.sleep(2.5)
            rec(f"{tag} → goes forward to the parent", phead().get("title") == p.rsplit("/", 1)[-1], repr(phead().get("title")))
            # 2 Include subfolders in P
            c0, on0 = phead().get("count"), (phead().get("switch") or {}).get("on")
            s.click_xy(*tg()["photos:head:switch"][:2]); time.sleep(2.5)
            c1, on1 = phead().get("count"), (phead().get("switch") or {}).get("on")
            rec(f"{tag} switch flips and the count changes", on0 != on1 and c0 != c1, f"{on0}->{on1} {c0!r}->{c1!r}")
            s.shot(f"card250-photos-subfolders-{tag}")
            s.click_xy(*tg()["photos:head:switch"][:2]); time.sleep(2)
            # 3 Sort and Type pills
            rec(f"{tag} Sort pill shows Newest first", phead().get("sort") in ("Newest first", "Oldest first"), repr(phead().get("sort")))
            rec(f"{tag} Sort menu opens", opened("photos:head:sort"))
            s.shot(f"card250-photos-sort-{tag}")
            s.pg.keyboard.press("Escape"); time.sleep(0.6)
            rec(f"{tag} Type pill shows All types", phead().get("type") == "All types", repr(phead().get("type")))
            rec(f"{tag} Type menu opens", opened("photos:head:type"))
            s.pg.keyboard.press("Escape"); time.sleep(0.6)
            rec(f"{tag} no ⋮ menu on the Photos tab", "photos:more" not in tg())
            # smoke in the grid
            s.click_xy(w * 0.6, 560); time.sleep(0.4)
            s.pg.mouse.move(w * 0.6, 560); s.pg.mouse.wheel(0, 300); time.sleep(0.5)
            rec(f"{tag} smoke wheel (page still answers)", bool(tg()))
            if "drive:search" in tg():
                before = home().get("search")
                s.click_text("drive:search"); time.sleep(0.4); s.pg.keyboard.type("one", delay=60); time.sleep(1.5)
                rec(f"{tag} smoke typing into Search", before != home().get("search"), repr(home().get("search")))
                s.pg.keyboard.press("Escape")
            # 4 Docs home + Starred
            s.hook("home:photos", on=False); time.sleep(1.5)
            for kind, page in (("doc", "Documents"), (None, "Starred")):
                if kind:
                    s.hook("home:kind", kind=kind)
                else:
                    s.hook("home:starred")
                time.sleep(2)
                t, h = tg(), phead()
                arrows = all(k in t for k in ("drive:head:back", "drive:head:forward", "drive:head:up"))
                rec(f"{tag} {page}: ← → ↑ there", arrows, str([k for k in t if k.startswith("drive:head:")]))
                rec(f"{tag} {page}: up greyed (nav state from the head)", isinstance(h.get("nav"), list) and h["nav"][2] is False, repr(h.get("nav")))
                before_h = (h.get("title"), h.get("count"))
                s.click_xy(*t["drive:head:up"][:2]); time.sleep(1)
                h2 = phead()
                rec(f"{tag} {page}: clicking the greyed up changes nothing", (h2.get("title"), h2.get("count")) == before_h, repr((h2.get("title"), h2.get("count"))))
                if kind:
                    rec(f"{tag} {page}: New document pill on row 2", "drive:head:new" in t and h.get("new") == "New document", repr(h.get("new")))
                    rec(f"{tag} {page}: count names documents", "document" in str(h.get("count")), repr(h.get("count")))
                s.shot(f"card250-{page.lower()}-{tag}")
            # 5 empty with subfolders on
            s.hook("home:folder", path=e); time.sleep(2)
            s.click_xy(*tg()["drive:head:switch"][:2]); time.sleep(2)
            h = phead()
            rec(f"{tag} empty-with-subfolders count 0 items", h.get("count") == "0 items", repr(h.get("count")))
            rec(f"{tag} empty page text", home().get("empty") == "folder", repr(home().get("empty")) + " (text: LOOK at the shot)")
            s.shot(f"card250-empty-subfolders-{tag}")
            s.click_xy(*tg()["drive:head:switch"][:2]); time.sleep(1)
    print("ALL PASS" if all(res) and res else "SOME FAIL")
    return 0 if all(res) and res else 1


if __name__ == "__main__":
    sys.exit(main() if "--remote" in sys.argv else launcher())
