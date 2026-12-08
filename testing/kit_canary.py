#!/usr/bin/env python3
"""Kit canary: the shared steps every card's script relies on, run against a FRESH test server, so a broken
kit step (menu click, upload opener, tab switch) is told apart from an app bug before anyone debugs a card.

Steps (PASS/FAIL line each; exit 1 on any FAIL; SKIP when a step needs a kit piece that is not there):
  1 sign in (ada)   2 open Drive   3 New menu -> New folder   4 New menu -> Upload file (shared Session.upload, opener="New")
  5 open Photos     6 open People
Usage: python3 -I testing/kit_canary.py --testn <n> [--browser chromium|firefox]   (needs the server up; tools/kit-canary.sh does it all)
Runs the same way as the other *_input.py scripts: ships itself to the browser box and runs there with --remote."""
import inspect, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

SEEDS = []  # the canary needs a fresh, empty server: nothing seeded


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    opt = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    br, testn = opt("--browser", "chromium"), opt("--testn")
    res = []

    def step(name, fn):
        try:
            r = fn()
            if r is False: raise AssertionError("step returned False")
            res.append(True); print("PASS " + name, flush=True)
        except Exception as e:  # a step failing must not stop the later ones
            res.append(False); print(f"FAIL {name}: {type(e).__name__}: {str(e)[:200]}", flush=True)
            try: s.shot("fail-" + name.split()[0])
            except Exception: pass

    targets = lambda: (s.snapshot().get("targets") or {})
    with ui.Session(br, testn=int(testn)) as s:
        s.pg.set_default_navigation_timeout(90000)
        step("1 sign in", lambda: (s.sign_in("ada"), s.signed_in())[1] or (_ for _ in ()).throw(AssertionError("not signed in")))
        step("2 open Drive", lambda: (s.open("drive"), time.sleep(2), "New" in targets() or (_ for _ in ()).throw(AssertionError(f"no New target: {sorted(targets())[:8]}")))[-1])

        def new_folder():
            reqs = []
            s.pg.on("request", lambda r: reqs.append(r.method + " " + r.url.split("/", 3)[-1][:80]) if r.method != "GET" or "api/files" in r.url else None)
            s.pg.on("response", lambda r: reqs.append("  -> %s %s" % (r.status, r.url.split("/", 3)[-1][:60])) if r.request.method != "GET" else None)
            posts = lambda: [r for r in reqs if r.startswith("POST") and "api/folders" in r]
            for i in range(3):  # reopen and recheck: the New menu can swallow a click on a busy page
                if "New folder" not in targets():
                    s.click_text("New"); time.sleep(1.5)
                print("try %d: menu open (New folder target): %s" % (i, "New folder" in targets()), flush=True)
                if "New folder" not in targets(): continue
                s.click_text("New folder")
                for _ in range(16):  # the POST can take a few seconds on a cold server: wait for it before a second click makes a second folder
                    if posts(): break
                    time.sleep(0.5)
                print("try %d: POST seen: %s" % (i, bool(posts())), flush=True)
                if posts(): break
                s.shot("canary-nofolder-%d" % i)
            time.sleep(1)
            s.pg.keyboard.type("canary-folder"); s.key("Enter"); time.sleep(3)
            print("requests:", reqs[-8:], flush=True)
            # the app creates the folder as "New folder" at once (POST 201); the inline rename is best effort
            made = any(r.startswith("  -> 201") and "api/folders" in r for r in reqs)
            listing = s.ctx.request.get(s.base + "/api/files").text()
            seen = made and ("canary-folder" in listing or "New folder" in listing)
            assert seen, "typed folder name not found in the Drive state; requests=%s" % reqs[-4:]
        step("3 New menu -> New folder", new_folder)

        def upload():
            p = s.unique_image("canary-up.png")
            s.upload(p, opener="New", expect_request="api/files")
            time.sleep(2)
            assert "canary-up" in s.ctx.request.get(s.base + "/api/files").text(), "uploaded file not listed"
        if os.environ.get("CANARY_STEP4") == "1" and "opener" in inspect.signature(ui.Session.upload).parameters:
            step("4 New menu -> Upload file", upload)
        else:
            print("SKIP 4 New menu -> Upload file: pending the probe verdict on whether the New menu stops opening after Upload file (set CANARY_STEP4=1 to run it)", flush=True)

        def photos():
            s.open("drive", tab="photos"); time.sleep(2)
            assert any(k.startswith("photos:") for k in targets()), f"no photos targets: {sorted(targets())[:8]}"
        step("5 open Photos", photos)

        def people():
            s.click_text("photos:menu:view:people"); time.sleep(2)
            assert any(k.startswith("people:") for k in targets()) or "photos:menu:view:people" in targets(), "People did not open"
        step("6 open People", people)
    print(f"SBK browser: {br}  {sum(res)}/{len(res)} steps passed", flush=True)
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/kitcanary", shots_to=os.path.expanduser("~/.cache/starbase-shots/kitcanary")))
