#!/usr/bin/env python3
"""Kept journey suite runner (testing/journeys/README.md).

  python3 testing/journeys/run.py --testn 21 --smoke [--only J08,J10] [--browsers chromium,firefox] [--light] [--out FILE.json]

Run it from a checkout on the machine that has ~/.claude/tools. It ships itself, the journeys and fixtures.py to the
browser box (ship_and_run), runs every journey in its own browser session, one red journey does not stop the rest,
writes the results JSON (per journey and browser: pass/fail, seconds, first error line, shot dir) and exits
0 all green / 1 any red / 2 setup error."""
import argparse, glob, importlib, io, json, os, sys, time, traceback, zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
UI = os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools"))


def pack():
    """journeys/*.py + smoke.txt + ../fixtures.py as one zip, shipped as a single extra file."""
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
        for p in glob.glob(os.path.join(HERE, "*.py")) + [os.path.join(HERE, "smoke.txt")]:
            if os.path.basename(p) != "run.py": z.write(p, os.path.basename(p))
        z.write(os.path.join(HERE, "..", "fixtures.py"), "fixtures.py")
    return buf.getvalue()


def local(a):
    sys.path.insert(0, UI)
    import starbase_ui as U
    if not (a.testn or a.url): print("need --testn N or --url", file=sys.stderr); return 2
    out = os.path.abspath(a.out or os.path.expanduser(f"~/.cache/starbase/journeys/run-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}.json"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    shots = os.path.expanduser(f"~/.cache/starbase-shots/journeys-{time.strftime('%H%M%S')}")
    argv = [x for x in sys.argv[1:] if x not in ("--remote",)]
    # remote writes results.json next to its shots: ship_and_run copies shots/ back
    rc = U.ship_and_run(os.path.abspath(__file__), argv, "/tmp/journeys", pyname="run.py", extra={"journeys.zip": pack()}, shots_to=shots)
    r = os.path.join(shots, "results.json")
    if os.path.exists(r):
        os.replace(r, out); print(f"results: {out}\nshots: {shots}")
    return rc


def remote(a):
    with zipfile.ZipFile("journeys.zip") as z: z.extractall("jr")
    sys.path.insert(0, os.path.abspath("jr")); sys.path.insert(0, os.getcwd())
    import starbase_ui as U
    ids = [l.strip() for l in open("jr/smoke.txt") if l.strip()] if a.smoke else None
    if a.only: ids = a.only.split(",")
    mods = []
    for f in sorted(glob.glob("jr/j*.py")):
        m = importlib.import_module(os.path.basename(f)[:-3])
        if ids is None or m.JOURNEY["id"] in ids: mods.append(m)
    if not mods: print("no journeys selected"); return 2
    results = []; os.makedirs("shots", exist_ok=True)
    for theme in (["light"] if a.light else ["dark"]):
        for br in a.browsers.split(","):
            for m in mods:
                j = m.JOURNEY; tag = f"{j['id']}-{br}-{theme}"; t0 = time.time(); err = None
                print(f"== {tag}", flush=True)
                try:
                    # page_white: Sheets/Docs keep a white sheet/page in dark mode (dark chrome only), so the kit's
                    # median-luminance proof would always call them "not dark": dark is switched on (set_theme) but not measured.
                    white = bool(j.get("page_white"))
                    with U.Session(br, testn=a.testn, base=a.url, theme=None if white else theme, outdir=f"shots/{tag}") as s:
                        if white: U.set_theme(s.ctx, theme == "dark")
                        m.run(s)
                except BaseException as e:  # a red journey must not stop the others
                    err = f"{type(e).__name__}: {str(e).splitlines()[0] if str(e) else ''}"[:300]; traceback.print_exc()
                results.append({"id": j["id"], "app": j["app"], "browser": br, "theme": theme, "ok": err is None,
                                "seconds": round(time.time() - t0, 1), "error": err, "shots": f"shots/{tag}"})
                print(("PASS " if err is None else "FAIL ") + tag + ("" if err is None else " " + err), flush=True)
    json.dump({"results": results}, open("shots/results.json", "w"), indent=1)
    red = [r for r in results if not r["ok"]]
    print(f"{len(results) - len(red)}/{len(results)} journeys green" + ("" if not red else "; RED: " + ", ".join(f"{r['id']} {r['browser']}" for r in red)), flush=True)
    return 1 if red else 0


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int); p.add_argument("--url"); p.add_argument("--smoke", action="store_true")
    p.add_argument("--only"); p.add_argument("--browsers", default="chromium,firefox"); p.add_argument("--light", action="store_true")
    p.add_argument("--out"); p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    sys.exit(remote(a) if a.remote else local(a))
