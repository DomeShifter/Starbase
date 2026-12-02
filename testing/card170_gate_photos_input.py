#!/usr/bin/env python3
# Last updated: 2026-12-02T07:59:26Z
"""Card 170 mockup gates B + C, the PHOTOS steps (verify helper), with real input. Seed first: card170_seed.py.
Usage: card170_gate_photos_input.py URL [--browser chromium|firefox] [--width 1280|960]
(ships itself to CT105 under xvfb; shots come back to ~/.cache/starbase-shots/c170vP)
B1 Photos: in bob's "Can view" folder the side menu Upload is greyed: a real click opens no menu
   (home.new.menu_open stays false); control: in ada/Holidays the same click opens the menu.
B4 Photos All photos: `photos:scope:count` reads "<N> pictures", it sits on the row under the title
   (0 < dy < 40 px from `photos:head:title`), and the grid bar shows no second count (countLines == 1).
C2 Photos held loading: every api/photos read is held from before the page opens, then the Photos switch
   goes on: home.photos.skeleton true, target `photos:loading-tiles` covers most of the content width.
   While the tiles show: click them, type in the search box (query == "zz"), wheel-scroll: the app keeps
   drawing (skeleton still true). Release the reads: tiles go (skeleton false) and pictures show (count > 0).
A missing key/target is a FAIL (no silent passes)."""
import json, os, re, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d: a[a.index(k) + 1] if k in a else d
    base, br, w = a[0], opt("--browser", "chromium"), int(opt("--width", "1280"))
    h = 800 if w >= 1280 else 720
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:400], flush=True)
    # ---- C2 first: the reads must be held before the page asks for them (the switch is remembered).
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        sz = lambda: s.snapshot("target_sizes") or {}
        ph = lambda: s.snapshot("home.photos") or {}
        s.sign_in("ada")
        # Frame 15 truth (c170v-P4): make sure ada has starred pictures, then count them from the server's
        # own listing (ctx.request is not caught by the route below). A 0 here would compare nothing = FAIL.
        s.ctx.request.post(base.rstrip("/") + "/api/login", data=json.dumps({"username": "ada", "password": "adapassword"}),
                           headers={"content-type": "application/json"})
        lib = s.ctx.request.get(base.rstrip("/") + "/api/photos?all=1&sort=taken&desc=1").json()
        def pics_of(j):  # the listing's picture list, whatever key it sits under; missing = FAIL below
            if isinstance(j, list): return [p for p in j if isinstance(p, dict) and "id" in p]
            for v in (j.values() if isinstance(j, dict) else []):
                if isinstance(v, list) and v and isinstance(v[0], dict) and "id" in v[0]: return v
            print("no picture list in api/photos:", str(j)[:300], flush=True); return []
        pics = pics_of(lib)
        for p in [p for p in pics if not p.get("starred")][:max(0, 2 - sum(1 for p in pics if p.get("starred")))]:
            s.ctx.request.post(base.rstrip("/") + f"/api/files/{p['id']}/star", data=json.dumps({"on": True}),
                               headers={"content-type": "application/json"})
        lib = s.ctx.request.get(base.rstrip("/") + "/api/photos?all=1&sort=taken&desc=1").json()
        fav_truth = sum(1 for p in pics_of(lib) if p.get("starred"))
        print("favourites on the server:", fav_truth, flush=True)
        held = []
        seen = []  # every photos request the page makes (Firefox: the route caught none in c170u-C)
        s.pg.on("request", lambda r: seen.append(r.url.split("/", 3)[-1][:80]) if "photos" in r.url else None)
        s.ctx.route("**/api/photos**", lambda route: held.append(route))
        s.open("drive", path="/?test"); s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(2)
        s.hook("home:photos", on=True); time.sleep(4)
        for _ in range(15):  # Firefox loads the app slower: its first Photos read can come seconds later
            if held: break
            time.sleep(1)
        # Firefox: the handler list stays empty although the library read (api/photos?all=1) only goes out once the
        # route is removed (c170v-P); so "held" = caught by the handler, or the library read not yet made.
        rec("C2 the library read is held", bool(held) or not any(u.startswith("api/photos?") for u in seen), [len(held), seen[:6]])
        rec("C2 skeleton shown while loading", ph().get("skeleton") is True, {k: ph().get(k) for k in ("skeleton", "loading", "count")})
        # Frame 14: the side-menu counts are null (not loaded) while the reads are held, never a "0".
        mc = ph().get("menu_counts")
        rec("C2 frame 14: menu_counts key present", isinstance(mc, dict) and len(mc) > 0, mc)
        rec("C2 frame 14: no 0 count while loading", isinstance(mc, dict) and len(mc) > 0 and 0 not in mc.values(), mc)
        lt, lz = tg().get("photos:loading-tiles"), sz().get("photos:loading-tiles")
        rec("C2 loading tiles cover the content", bool(lt and lz and lz[0] > 0.45 * w and lz[1] > 200), [lt, lz])
        s.pg.mouse.move(w - 5, h - 5); time.sleep(0.5); s.shot(f"{br}-{w}-c2-loading")
        if lt:
            s.click_xy(lt[0], lt[1]); time.sleep(1)
            s.pg.mouse.move(lt[0], lt[1]); s.pg.mouse.wheel(0, 600); time.sleep(1)
        rec("C2 click + wheel on the tiles: still drawing tiles", ph().get("skeleton") is True, ph().get("skeleton"))
        s.click_text("workspace:search"); s.pg.keyboard.type("zz"); time.sleep(1.5)
        rec("C2 typed into search while loading", ph().get("query") == "zz", ph().get("query"))
        s.click_text("workspace:search"); s.pg.keyboard.press("End"); s.pg.keyboard.press("Backspace"); s.pg.keyboard.press("Backspace"); time.sleep(1)
        rec("C2 search cleared again", ph().get("query") in ("", None), ph().get("query"))
        s.ctx.unroute("**/api/photos**")
        for r in held:
            try: r.continue_()
            except Exception: pass
        for _ in range(20):
            if ph().get("skeleton") is False and (ph().get("count") or 0) > 0: break
            time.sleep(1)
        rec("C2 released: tiles gone, pictures shown", ph().get("skeleton") is False and (ph().get("count") or 0) > 0,
            [{k: ph().get(k) for k in ("skeleton", "loading", "count", "total", "query", "error")}, seen[-6:]])
        rec("C2 no loading-tiles target after load", "photos:loading-tiles" not in tg(), "")
        mc2 = ph().get("menu_counts") or {}
        rec("C2 frame 14: All photos count shown after load", isinstance(mc2.get("all", mc2.get("photos")), int) and mc2.get("all", mc2.get("photos")) > 0, mc2)
        # Frame 15 (c170u-I): Favourites has its count once the library loaded, without opening Favourites
        # (a number, not null; never opened in this session, so the tab is still All photos).
        rec("C2 frame 15: Favourites count shown without opening Favourites",
            isinstance(mc2.get("favourites"), int) and ph().get("tab") != "favourites", mc2)
        rec("C2 frame 15: Favourites count = the server's starred count (> 0)",
            fav_truth > 0 and mc2.get("favourites") == fav_truth, [fav_truth, mc2.get("favourites")])
    # ---- B1 + B4
    with Session(br, base=base, theme="dark") as s:
        tg = lambda: s.snapshot("targets") or {}
        ph = lambda: s.snapshot("home.photos") or {}
        tree = lambda: (ph().get("tree") or {}).get("tree") or {}
        head = lambda: ph().get("head") or {}
        menu_open = lambda: ((s.snapshot("home.new") or {}).get("menu_open"))
        s.sign_in("ada")
        s.open("drive", tab="photos"); s.pg.set_viewport_size({"width": w, "height": h}); time.sleep(4)
        def fclip():
            c, z = tg().get("photos:menu:folders"), (s.snapshot("target_sizes") or {}).get("photos:menu:folders")
            assert c and z, "no photos:menu:folders target"
            return (c[0] - z[0] / 2, c[1] - z[1] / 2 + 4, c[0] + z[0] / 2, c[1] + z[1] / 2 - 4)
        def open_row(rid):
            for _ in range(10):  # the tree fills in after the library read
                if f"photos:tree:row:{rid}" in tg(): break
                time.sleep(1)
            if f"photos:tree:row:{rid}" not in tg():
                print("rows:", sorted(k for k in tg() if k.startswith("photos:tree:row:"))[:8], flush=True)
                return False
            s.reach(f"photos:tree:row:{rid}", fclip()); time.sleep(1.5)
            s.click_text(f"photos:tree:row:{rid}", clip=fclip()); time.sleep(3)
            return tree().get("selected") == rid
        # control: own folder, Upload opens its menu
        # A fresh session shows My files closed: open it with a real click, then Holidays under it.
        if "photos:tree:row:ada/Holidays" not in tg():
            open_row("ada"); time.sleep(1)
        rec("B1 control: open ada/Holidays", open_row("ada/Holidays"), tree().get("selected"))
        rec("B1 menu_open key present", menu_open() is not None, s.snapshot("home.new"))
        s.click_text("photos:menu:upload"); time.sleep(1.5)
        rec("B1 control: Upload opens its menu in an own folder", menu_open() is True, menu_open())
        s.pg.keyboard.press("Escape"); time.sleep(1)
        shared = next((r for r, n in zip(tree().get("rows") or [], tree().get("notes") or []) if "bob" in n.lower() and "can view" in n.lower()), None)
        rec("B1 open bob's Can view folder", shared is not None and open_row(shared), shared)
        rec("B1 header says Can view", head().get("chip") == "Can view", head())
        s.click_text("photos:menu:upload"); time.sleep(1.5)
        rec("B1 Upload greyed: a click opens no menu", menu_open() is False, menu_open())
        up = tg().get("photos:menu:upload")
        if up:
            s.pg.mouse.move(up[0], up[1]); time.sleep(1.5)
        s.shot(f"{br}-{w}-b1-viewonly-upload")
        s.pg.keyboard.press("Escape"); time.sleep(0.5)
        s.click_text("photos:menu:view:all"); time.sleep(3)
        hd = head(); t, c = tg().get("photos:head:title"), tg().get("photos:scope:count")
        rec("B4 All photos count reads '<N> pictures'", bool(re.fullmatch(r"[\d,]+ pictures?", hd.get("count") or "")), hd)
        rec("B4 count on the row under the title", bool(t and c and 0 < c[1] - t[1] < 40), [t, c])
        rec("B4 no second count in the grid bar", len(ph().get("countLines") or []) == 1, ph().get("countLines"))
        s.pg.mouse.move(w - 5, h - 5); time.sleep(0.5); s.shot(f"{br}-{w}-b4-all")
    print("ALL PASS" if res and all(res) else "FAILED")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        main()
    else:
        import starbase_ui as ui
        d = os.path.expanduser("~/.cache/starbase-shots/c170vP")
        sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], f"/tmp/c170vP-gate-{os.getpid()}", pyname="p.py", shots_to=d))
