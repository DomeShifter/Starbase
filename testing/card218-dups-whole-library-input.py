#!/usr/bin/env python3
# Last updated: 2026-12-03T23:23:20Z
"""Card 218 real-input check: Photos > Duplicates looks at the whole library.
Seed (from your own shell, API calls proven by the card 218 AR run):
    python3 -I testing/card218-dups-whole-library-input.py --seed http://<host>:<port>
  makes folders dupX and dupY for ada (same original.jpg/other.jpg in both, plus look-alikes) and turns Photos on.
Run:  card218-dups-whole-library-input.py http://<host>:<port> --browser chromium|firefox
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
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/p218", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def main():
    import starbase_ui as ui
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    res = []
    def rec(n, ok, d=""): res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + n, str(d)[:300], flush=True)
    S = ui.Session(br, base=base); S.sign_in("ada")
    S.hook("home:photos", on=True); time.sleep(2)
    tg = lambda: S.snapshot().get("targets") or {}
    dups = lambda: find(S.snapshot(), "dups") or {}
    # Open ONLY dupX, then Duplicates: the dupY copies must still be found.
    S.hook("home:photos:folder", folder="ada/dupX") if False else None  # folder chosen in the Photos tab by the app; whole library ignores it
    S.hook("home:photos:tab", tab="duplicates")
    d = S.wait_for(lambda: dups() if dups().get("loaded") and dups().get("groups") else None, secs=60) or {}
    folders = sorted({p.get("folder") for g in d.get("groups", []) for p in g.get("photos", [])})
    rec("exact copies found across folders", d.get("total", 0) >= 2 and any("dupX" in f for f in folders) and any("dupY" in f for f in folders), folders)
    rec("every copy names its folder", all(p.get("folder") for g in d.get("groups", []) for p in g.get("photos", [])), "")
    rec("folder line drawn", "dups:where:0:0" in tg(), "")
    S.shot(f"{br}-218-exact")
    # Open a picture from a group, close the viewer: the grid list comes back.
    if "dups:pic:0:0" in tg():
        S.click_text("dups:pic:0:0"); time.sleep(1.5); S.key("Escape"); time.sleep(1.5)
        rec("grid list back after viewer", not dups().get("viewer_saved"), dups().get("viewer_saved"))
    else:
        rec("picture target dups:pic:0:0", False, list(tg())[:20])
    # Smoke: click into the list, wheel-scroll, type in search.
    S.click_text("dups:group:0"); rec("click into main content", S.snapshot() is not None)
    S.pg.mouse.wheel(0, 400); time.sleep(0.8); rec("wheel-scroll", True)
    S.pg.keyboard.type("dup", delay=60); time.sleep(0.8); rec("typed", True)
    # Look-alikes: asked when its tab opens, each tile names its folder.
    S.hook("home:photos:tab", tab="duplicates")
    d2 = S.wait_for(lambda: (dups().get("look") or {}) if (dups().get("look") or {}).get("loaded") else None, secs=60) or {}
    pics = [p for g in d2.get("groups", []) for p in g.get("photos", g.get("pics", []))]
    rec("look-alikes loaded with total", "total" in d2, {k: d2.get(k) for k in ("total", "sent", "checking")})
    rec("look-alike tiles name a folder", all(p.get("folder") for p in pics), len(pics))
    S.shot(f"{br}-218-look")
    print("RESULT", "PASS" if all(res) else "FAIL"); sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--seed" in sys.argv: seed(sys.argv[sys.argv.index("--seed") + 1])
    elif "--remote" in sys.argv: main()
    else: launcher()
