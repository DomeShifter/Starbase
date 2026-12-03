#!/usr/bin/env python3
# Last updated: 2026-12-03T23:23:20Z
"""Card 218 real-input check: Photos > Duplicates looks at the whole library.
Seed (from your own shell, API calls proven by the card 218 AR run):
    python3 -I testing/card218-dups-whole-library-input.py --seed http://<host>:<port>
  makes folders dupX and dupY for ada (same original.jpg/other.jpg in both, plus look-alikes) and turns Photos on.
Run:  SBK_BROWSER=<b> python3 testing/card218-dups-whole-library-input.py <TESTN> <chromium|firefox>  (ships itself to the browser box)
Checks (each asserted through the test hook / house targets): with ONLY dupX open, Exact copies still lists the
dupX/dupY pairs (total from the server >= 2, every copy names its folder); Look-alikes tab names a folder per tile;
open a picture from a group and close it -> the grid list comes back (viewer_saved false); smoke: click into the
group list, wheel-scroll it, type into the search box. Shots: <browser>-218-exact, <browser>-218-look."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))


def seed(url):
    import tempfile, importlib.util
    here = os.path.dirname(os.path.abspath(__file__))
    sys.path.insert(0, here)
    spec = importlib.util.spec_from_file_location("l", os.path.join(here, "card199-photos-lookalikes-input.py"))
    l = importlib.util.module_from_spec(spec); spec.loader.exec_module(l)
    from seed import Client, q
    c = Client(url); c.call("POST", "api/login", {"username": "ada", "password": "adapassword"})
    plan = {"dupX": ["original.jpg", "smaller.jpg", "beach.jpg", "other.jpg"], "dupY": ["original.jpg", "beach-small.jpg", "resaved.jpg", "other.jpg"]}
    with tempfile.TemporaryDirectory() as t:
        l.make(t)
        for f, ns in plan.items():
            p = c.call("POST", "api/folders?" + q(name=f)).get("path") or f
            for n in ns:
                c.call("POST", "api/files?" + q(folder=p, name=n, as_is=1), open(os.path.join(t, n), "rb").read(), "application/octet-stream")
            c.call("POST", "api/photos/enable?" + q(folder=p))
            print("seeded", p, flush=True)


def find(d, key):
    """The first dict under `key` anywhere in the hook snapshot."""
    if isinstance(d, dict):
        if key in d and isinstance(d[key], dict): return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None: return r
    elif isinstance(d, list):
        for v in d:
            r = find(v, key)
            if r is not None: return r
    return None


def launcher():
    import starbase_ui as ui
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/p218", pyname="p.py",
                             shots_to=os.path.expanduser("~/.cache/starbase-shots/b218/shots")))


def main():
    import starbase_ui as ui
    a = [x for x in sys.argv[1:] if x != "--remote"]
    testn = int(a[0]); br = a[1] if len(a) > 1 else (os.environ.get("SBK_BROWSER") or "chromium")
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    with ui.Session(br, testn=testn, outdir="shots", theme="dark") as S:
        S.sign_in("ada"); S.pg.set_viewport_size({"width": 1280, "height": 900})
        S.open("drive"); time.sleep(1); S.hook("home:photos", on=True); time.sleep(2.5)
        tg = lambda: S.snapshot().get("targets") or {}
        dups = lambda: find(S.snapshot(), "dups") or {}
        # 1. Open ONLY dupX: a real click on its row in the side menu (expand My files first if needed).
        row = lambda: next((k for k in tg() if k.startswith("photos:tree:row:") and k.endswith("/dupX")), None)
        if not S.wait_for(row, secs=10):
            tog = next((k for k in tg() if k.startswith("photos:tree:toggle:") and k.count("/") == 0), None)
            if tog: S.click_text(tog); time.sleep(1.5)
        r = S.wait_for(row, secs=15)
        rec("dupX row in the side menu", bool(r), [k for k in tg() if k.startswith("photos:tree:")][:12])
        if r: S.click_text(r); time.sleep(2)
        fo = S.snapshot("home.photos.folder") or ""
        rec("only dupX open", str(fo).endswith("dupX"), fo)
        # 2. Duplicates (real click in the side menu): dupX AND dupY copies are found.
        S.click_text("photos:menu:view:duplicates"); time.sleep(1.5)
        d = S.wait_for(lambda: dups() if dups().get("loaded") and dups().get("groups") else None, secs=60) or {}
        folders = sorted({p.get("folder") or "" for g in d.get("groups", []) for p in g.get("photos", [])})
        rec("exact copies found across folders (dupX open)", d.get("total", 0) >= 2 and any("dupX" in f for f in folders) and any("dupY" in f for f in folders), {"total": d.get("total"), "folders": folders})
        rec("every copy names its folder", bool(folders) and all(folders), "")
        rec("folder line drawn", "dups:where:0:0" in tg(), "")
        time.sleep(1.5); S.shot(f"{br}-218-exact")
        # 3. Open a picture from a group, close the viewer: the grid list comes back.
        if "dups:pic:0:0" in tg():
            S.click_text("dups:pic:0:0"); time.sleep(1.5)
            opened = bool(dups().get("viewer_saved"))
            S.key("Escape"); time.sleep(1.5)
            rec("viewer opened from a group", opened, "")
            rec("grid list back after viewer", not dups().get("viewer_saved") and "dups:group:0" in tg(), dups().get("viewer_saved"))
        else:
            rec("picture target dups:pic:0:0", False, list(tg())[:20])
        # 4. Smoke on the group list: click into it (stays on Duplicates, no viewer), wheel-scroll (list or screen moves).
        if "dups:group:0" in tg():
            S.click_text("dups:group:0"); time.sleep(0.8)
            rec("click into main content", dups().get("loaded") and not dups().get("viewer_saved") and "dups:group:0" in tg(), "")
            y0 = tg()["dups:group:0"][1]; before = S.pg.screenshot()
            S.pg.mouse.move(640.0, 500.0); S.pg.mouse.wheel(0, 500); time.sleep(1)
            y1 = (tg().get("dups:group:0") or [0, -9999])[1]
            rec("wheel-scroll moves the list", y1 != y0 or S.pg.screenshot() != before, {"y0": y0, "y1": y1})
            S.pg.mouse.wheel(0, -3000); time.sleep(0.6)
        else:
            rec("group target dups:group:0", False, "")
        # 5. Look-alikes (real click on its tab): asked when the tab opens, each tile names its folder.
        tab = S.wait_for(lambda: next((k for k in tg() if k.startswith("tab:Look-alikes")), None), secs=15)
        rec("Look-alikes tab drawn", bool(tab), "")
        if tab: S.click_text(tab)
        d2 = S.wait_for(lambda: (dups().get("look") or {}) if (dups().get("look") or {}).get("loaded") else None, secs=60) or {}
        pics = [p for g in d2.get("groups", []) for p in g.get("photos", g.get("pics", []))]
        rec("look-alikes loaded with total", "total" in d2, {k: d2.get(k) for k in ("total", "sent", "checking")})
        rec("look-alike tiles name a folder", bool(pics) and all(p.get("folder") for p in pics), len(pics))
        time.sleep(2); S.shot(f"{br}-218-look")
        # 6. Smoke: type into the search box (the typed text reaches the query).
        S.click_text("photo-search"); S.pg.keyboard.type("dup", delay=60); time.sleep(1.2)
        q = S.snapshot("home.photos.query")
        rec("typed into search", q == "dup", q)
    print("RESULT", "PASS" if all(res) else "FAIL", flush=True); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--seed" in sys.argv: seed(sys.argv[sys.argv.index("--seed") + 1])
    elif "--remote" in sys.argv: main()
    else: launcher()
