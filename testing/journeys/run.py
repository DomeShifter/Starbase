#!/usr/bin/env python3
"""Kept journey suite runner (testing/journeys/README.md).

  python3 testing/journeys/run.py --testn 21 --smoke [--only J08,J10] [--browsers chromium,firefox] [--light] [--out FILE.json]

Run it from a checkout on the machine that has ~/.claude/tools. It ships itself, the journeys and fixtures.py to the
browser box (ship_and_run), runs every journey in its own browser session, one red journey does not stop the rest,
writes the results JSON (per journey and browser: pass/fail, seconds, first error line, shot dir, invalid) and exits
0 all green / 1 any red / 2 usage error / 3 INVALID (a journey's setup failed or the server does not meet a journey's
NEEDS, and nothing was red: the TEST was broken, it says nothing about the product)."""
import argparse, ast, glob, importlib, io, json, os, shutil, sys, time, traceback, zipfile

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


def journey_id(path):
    """JOURNEY['id'] read with ast (the journey is not imported on this side)."""
    for n in ast.parse(open(path).read()).body:
        if isinstance(n, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "JOURNEY" for t in n.targets):
            return ast.literal_eval(n.value).get("id")


def needs_check(a, U):
    """NEEDS of the selected journeys, checked against the running test server before anything is shipped.
    Returns a list of 'Jnn: reason' ([] = all met, or no journey declares NEEDS)."""
    if not a.testn or not hasattr(U, "declared_needs"): return []
    ids = a.only.split(",") if a.only else ([l.strip() for l in open(os.path.join(HERE, "smoke.txt")) if l.strip()] if a.smoke else None)
    why, facts = [], None
    for f in sorted(glob.glob(os.path.join(HERE, "j*.py"))):
        if ids is not None and journey_id(f) not in ids: continue
        try: nd = U.declared_needs(f)
        except (OSError, SyntaxError, ValueError) as e: why.append(f"{os.path.basename(f)}: NEEDS unreadable: {e}"); continue
        if not nd: continue
        facts = facts or U.server_facts(a.testn)
        why += [f"{journey_id(f)}: {w}" for w in U.needs_mismatch(nd, facts)]
    return why


def local(a):
    sys.path.insert(0, UI)
    import starbase_ui as U
    if not (a.testn or a.url): print("need --testn N or --url", file=sys.stderr); return 2
    why = needs_check(a, U)
    if why: print("INVALID: setup failed: test server does not match NEEDS: " + "; ".join(why), flush=True); return 3
    out = os.path.abspath(a.out or os.path.expanduser(f"~/.cache/starbase/journeys/run-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}.json"))
    os.makedirs(os.path.dirname(out), exist_ok=True)
    shots = os.path.expanduser(f"~/.cache/starbase-shots/journeys-{time.strftime('%H%M%S')}")
    argv = [x for x in sys.argv[1:] if x not in ("--remote",)]
    # remote writes results.json next to its shots: ship_and_run copies shots/ back
    rc = U.ship_and_run(os.path.abspath(__file__), argv, "/tmp/journeys", pyname="run.py", extra={"journeys.zip": pack()}, shots_to=shots)
    r = os.path.join(shots, "results.json")
    if os.path.exists(r):
        shutil.move(r, out); print(f"results: {out}\nshots: {shots}")  # move: --out may be on another filesystem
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
                j = m.JOURNEY; tag = f"{j['id']}-{br}-{theme}"; t0 = time.time(); err = None; invalid = False
                print(f"== {tag}", flush=True)
                if hasattr(U, "reset_phase"): U.reset_phase()  # each journey starts outside a setup phase
                try:
                    with U.Session(br, testn=a.testn, base=a.url, theme=theme, outdir=f"shots/{tag}") as s:
                        m.run(s)
                except BaseException as e:  # a red journey must not stop the others
                    err = f"{type(e).__name__}: {str(e).splitlines()[0] if str(e) else ''}"[:300]; traceback.print_exc()
                    # SetupError = the journey's `with s.setup():` block failed (sign-in, folder, seed): test broken, not the product
                    invalid = isinstance(e, getattr(U, "SetupError", ()))
                results.append({"id": j["id"], "app": j["app"], "browser": br, "theme": theme, "ok": err is None, "invalid": invalid,
                                "seconds": round(time.time() - t0, 1), "error": err, "shots": f"shots/{tag}"})
                print(("PASS " if err is None else "INVALID " if invalid else "FAIL ") + tag + ("" if err is None else " " + err), flush=True)
    json.dump({"results": results}, open("shots/results.json", "w"), indent=1)
    red = [r for r in results if not r["ok"] and not r["invalid"]]
    inv = [r for r in results if r["invalid"]]
    print(f"{len(results) - len(red) - len(inv)}/{len(results)} journeys green" + ("" if not red else "; RED: " + ", ".join(f"{r['id']} {r['browser']}" for r in red))
          + ("" if not inv else "; INVALID (test broken, not the product): " + ", ".join(f"{r['id']} {r['browser']}" for r in inv)), flush=True)
    return 1 if red else 3 if inv else 0


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int); p.add_argument("--url"); p.add_argument("--smoke", action="store_true")
    p.add_argument("--only"); p.add_argument("--browsers", default="chromium,firefox"); p.add_argument("--light", action="store_true")
    p.add_argument("--out"); p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    sys.exit(remote(a) if a.remote else local(a))
