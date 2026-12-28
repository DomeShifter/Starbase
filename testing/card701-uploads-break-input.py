#!/usr/bin/env python3
"""Real-input check of card 701 (an upload over a connection that breaks):
  starbase-browser-kit run b701 testing/card701-uploads-break-input.py [firefox] [light]
1 New > Upload folder with 40 files in five folders. After some are saved the browser goes offline for 20 seconds. The
  bar says it waits; when the browser is online again everything goes on by itself. Every file is there once.
2 The same with every fifth answer lost on the way back though the server did what was asked. Every file is there once,
  every folder was made once.
3 A Wi-Fi sign-in page answers instead of the server, also for "Upload folder": nothing is counted as uploaded and no
  folder is left out; once the page is gone everything is saved.
4 The sign-in ends while files wait. The bar says so; after signing in again they are saved.
The clicks, the picked folder, the server and "offline" are real; lost answers and the sign-in page are put in between."""
import json, os, sys, time
from urllib.parse import quote, urlparse, parse_qs
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
J = {"content-type": "application/json"}
FAILS = []


def check(ok, what, detail=""):
    print(("PASS " if ok else "FAIL ") + what + ("" if ok or detail == "" else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def main(browser, theme):
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        tag = f"{browser}-{theme}"
        with s.setup():
            s.sign_in("ada")
            # A second sign-in: it still answers while the page is offline or signed out.
            ada = s.pw.request.new_context()
            login = json.dumps({"username": "ada", "password": "adapassword"})
            r = ada.post(s.base + "/api/login", data=login, headers=J)
            s.need(r.ok, "ada signed in", r.status)
            box = s.new_folder("Breaks")
            disk = os.path.abspath(os.path.join(s.outdir, s.unique("disk")))

            def folder_of(name, n):
                for i in range(n):
                    p = os.path.join(disk, name, f"d{i % 5}", f"f{i:02}.txt")
                    os.makedirs(os.path.dirname(p), exist_ok=True)
                    open(p, "wb").write(os.urandom(2000))
                return os.path.join(disk, name), sorted(f"{name}/d{i % 5}/f{i:02}.txt" for i in range(n))

        def listing():
            files = ada.get(s.base + "/api/files").json()["files"]
            return sorted(f"{f['folder']}/{f['name']}"[len(box) + 1:] for f in files if f"{f['folder']}/".startswith(box + "/"))

        def folders(name):
            return sorted(f[len(box) + 1:] for f in ada.get(s.base + "/api/files").json()["folders"] if f.startswith(f"{box}/{name}"))

        def of(name):
            return [f for f in listing() if f.startswith(name)]

        def up():
            return s.snapshot("home.uploads") or {}

        def open_box():
            s.open("drive", path=f"/?test&dir={quote(box)}")
            s.need(s.wait_for(lambda: "New" in (s.snapshot("targets") or {}), 60), "the folder is open")
            time.sleep(2)

        # 1
        saved = [0]

        def slowly(route):
            if route.request.method == "POST":
                saved[0] += 1
                time.sleep(0.15)
            route.continue_()
        s.pg.route("**/api/files?*", slowly)
        open_box()
        top, want = folder_of("Off", 40)
        s.upload([top], target="Upload folder", opener="New")
        s.need(s.wait_for(lambda: saved[0] > 5, 30, 0.1), "some files are saved")
        s.ctx.set_offline(True)
        check(s.wait_for(lambda: up().get("waits_for") == "waiting for the connection, goes on by itself", 15), f"{tag} 1: the bar says that it waits", up())
        s.pg.wait_for_timeout(20000)  # not time.sleep: held requests only go on while Playwright runs
        check(up().get("failed") == 0 and up().get("left_out") == [], f"{tag} 1: no file failed meanwhile", up())
        s.shot(f"701-{tag}-4-offline")
        s.ctx.set_offline(False)
        s.wait_for(lambda: up().get("done") == 40, 90)
        check(of("Off") == want, f"{tag} 1: all 40 are there, once each", of("Off"))
        s.pg.unroute("**/api/files?*")

        # 2
        n = [0]

        def losing(route):
            if route.request.method != "POST":
                return route.continue_()
            n[0] += 1
            if n[0] % 5 == 0:
                route.fetch()
                return route.abort()
            route.continue_()
        for what in ("**/api/files?*", "**/api/folders?*"):
            s.pg.route(what, losing)
        open_box()
        top, want = folder_of("Bad", 40)
        s.upload([top], target="Upload folder", opener="New")
        s.wait_for(lambda: up().get("done") == 40, 120)
        check(of("Bad") == want, f"{tag} 2: all 40 are there, once each", of("Bad"))
        check(folders("Bad") == ["Bad"] + [f"Bad/d{i}" for i in range(5)], f"{tag} 2: each folder once", folders("Bad"))
        for what in ("**/api/files?*", "**/api/folders?*"):
            s.pg.unroute(what)

        # 3
        def portal(route):
            route.fulfill(status=200, content_type="text/html", body="<html>Welcome to our hotel</html>")
        # The page's own list of files stays readable: the window must not look broken for another reason.
        hotel = ("**/api/files?*", "**/api/folders?*", "**/api/files/uploads*")
        open_box()
        for what in hotel:
            s.pg.route(what, portal)
        top, want = folder_of("Hotel", 10)
        s.upload([top], target="Upload folder", opener="New")
        check(s.wait_for(lambda: up().get("waits_for") == "waiting for the connection, goes on by itself", 30), f"{tag} 3: the bar says that it waits", up())
        s.pg.wait_for_timeout(20000)
        check((up().get("done"), up().get("failed"), up().get("left_out")) == (0, 0, []), f"{tag} 3: nothing saved, nothing given up", up())
        s.shot(f"701-{tag}-5-portal")
        for what in hotel:
            s.pg.unroute(what)
        s.wait_for(lambda: up().get("done") == 10, 90)
        check(of("Hotel") == want, f"{tag} 3: without the page all 10 are saved", (of("Hotel"), up()))

        # 4
        s.pg.on("dialog", lambda d: d.accept())
        open_box()
        cookies = s.ctx.cookies()
        s.ctx.clear_cookies()
        top, want = folder_of("Out", 5)
        s.upload([top], target="Upload folder", opener="New")
        check(s.wait_for(lambda: up().get("waits_for") == "sign in to go on", 20), f"{tag} 4: the bar asks to sign in", up())
        s.shot(f"701-{tag}-6-signed-out")
        s.ctx.add_cookies(cookies)  # signed in again, in another tab
        s.wait_for(lambda: up().get("done") == 5, 60)
        check(of("Out") == want, f"{tag} 4: after signing in again all are saved", (of("Out"), up()))


if __name__ == "__main__":
    main("firefox" if "firefox" in sys.argv[1:] else os.environ.get("SBK_BROWSER") or "chromium", "light" if "light" in sys.argv[1:] else "dark")
    print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)
