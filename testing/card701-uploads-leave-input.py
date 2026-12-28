#!/usr/bin/env python3
"""Real-input check of card 701 (leaving the page while files upload):
  starbase-browser-kit run b701 testing/card701-uploads-leave-input.py [firefox] [light]
1 New > Upload file with three files whose saving is held up on its way. The page is loaded again: the browser asks. Stay:
  nothing is lost, the files are saved once they go on. Loaded again then: nothing is asked.
2 New > Upload folder with a file the server has no room for. It is named with the reason (the picture shows its folder too), and leaving
  asks. "Retry" with room again: it is saved, and leaving asks nothing.
3 Cancel in the middle of an upload names what was dropped; "Clear" puts that away.
The clicks, the picked files, the browser's question and the saving are real; the hold-up and "no room" are put in between."""
import json, os, sys, time
from urllib.parse import quote, urlparse, parse_qs
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, os.path.expanduser("~/.claude/tools/lib"))
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
FAILS = []


def check(ok, what, detail=""):
    print(("PASS " if ok else "FAIL ") + what + ("" if ok or detail == "" else f" ({str(detail)[:400]})"), flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def main(browser, theme):
    with Session(browser, outdir=os.environ.get("SBK_SHOTS", "shots"), theme=theme) as s:
        tag = f"{browser}-{theme}"
        asked = []
        stay = [True]

        def dialog(d):
            asked.append(d.type)
            d.dismiss() if stay[0] and d.type == "beforeunload" else d.accept()
        with s.setup():
            s.sign_in("ada")
            ada = s.ctx.request
            box = s.new_folder("Leaving")
            disk = os.path.abspath(os.path.join(s.outdir, s.unique("disk")))

            def put(path, data):
                path = os.path.join(disk, path)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                open(path, "wb").write(data)
                return path
            s.pg.on("dialog", dialog)

        def listing(under):
            files = ada.get(s.base + "/api/files").json()["files"]
            return sorted(f"{f['folder']}/{f['name']}"[len(under) + 1:] for f in files if f"{f['folder']}/".startswith(under + "/"))

        def open_folder(path):
            s.open("drive", path=f"/?test&dir={quote(path)}")
            s.need(s.wait_for(lambda: "New" in (s.snapshot("targets") or {}), 60), f"{path} is open")
            time.sleep(2)

        def up():
            return s.snapshot("home.uploads") or {}

        def load_again():
            """What the browser asked when the page goes to another address. Not location.reload(): after one
            "stay" Firefox ignores the next, though the page lets go (measured 28 Dec)."""
            asked.clear()
            s.pg.evaluate("() => { window.__same = true; setTimeout(() => { location.href = location.pathname + location.search + '&again=' + Date.now(); }, 50); }")
            s.pg.wait_for_timeout(4000)  # not time.sleep: the browser's question is only heard while Playwright runs
            return list(asked)

        def same_page():
            return s.pg.evaluate("() => window.__same === true")

        held, holding = [], [True]

        def saving(route):
            q = parse_qs(urlparse(route.request.url).query)
            if route.request.method == "POST" and "name" in q and holding[0]:
                held.append(route)
            else:
                route.continue_()

        def go_on():
            holding[0] = False
            while held:
                held.pop().continue_()

        # 1
        s.pg.route("**/api/files?*", saving)
        open_folder(box)
        s.upload([put(f"one/{n}.txt", n.encode() * 50) for n in "abc"], target="Upload file", opener="New")
        s.need(s.wait_for(lambda: len(held) == 2, 30), "two files are on their way")
        got = load_again()
        check(got == ["beforeunload"], f"{tag} 1: leaving during an upload asks", got)
        check(same_page() and up().get("total") == 3, f"{tag} 1: who stays keeps the three files", up())
        s.shot(f"701-{tag}-1-uploading")
        go_on()
        s.wait_for(lambda: len(listing(box)) == 3, 30)
        check(listing(box) == ["a.txt", "b.txt", "c.txt"], f"{tag} 1: they are saved", listing(box))
        s.wait_for(lambda: up().get("busy") is False, 20)
        got = load_again()
        check(got == [] and not same_page(), f"{tag} 1: nothing is asked once they are", got)

        # 2
        full = [True]

        def no_room(route):
            q = parse_qs(urlparse(route.request.url).query)
            if route.request.method == "POST" and q.get("name") == ["film.txt"] and full[0]:
                return route.fulfill(status=507, content_type="application/json", body=json.dumps({"error": "not enough space on the server"}))
            route.continue_()
        s.pg.unroute("**/api/files?*")
        s.pg.route("**/api/files?*", no_room)
        open_folder(box)
        put("Trip/top.txt", b"top")
        put("Trip/deep/film.txt", b"film")
        s.upload([os.path.join(disk, "Trip")], target="Upload folder", opener="New")
        s.wait_for(lambda: up().get("busy") is False and up().get("total") == 2, 40)
        # Words on the canvas can't be read here: the page's own list says name and reason, the picture (and
        # upload_leave_tests) the folder in front of it.
        failed = [(f["name"], f["state"]) for f in up().get("files", []) if f["state"].startswith("failed")]
        check(failed == [("film.txt", "failed: not enough space on the server")], f"{tag} 2: the failed file is named with the reason", failed)
        s.shot(f"701-{tag}-2-failed")
        got = load_again()
        check(got == ["beforeunload"] and same_page(), f"{tag} 2: leaving asks while a file has not arrived", got)
        full[0] = False
        s.click_text("Retry")
        s.wait_for(lambda: "Trip/deep/film.txt" in listing(box), 30)
        check("Trip/deep/film.txt" in listing(box), f"{tag} 2: sent again, it is saved", listing(box))
        time.sleep(2)
        got = load_again()
        check(got == [] and not same_page(), f"{tag} 2: then nothing is asked", got)

        # 3
        s.pg.unroute("**/api/files?*")
        holding[0] = True
        s.pg.route("**/api/files?*", saving)
        open_folder(box)
        s.upload([put(f"three/{n}.txt", n.encode() * 50) for n in ("late1", "late2", "late3")], target="Upload file", opener="New")
        s.need(s.wait_for(lambda: len(held) == 2, 30), "two files are on their way")
        s.click_text("Cancel")
        s.wait_for(lambda: up().get("left_out"), 10)
        left = up().get("left_out")
        check(left == [{"name": "late3.txt", "why": "you cancelled before it was sent"}], f"{tag} 3: Cancel names what was dropped", left)
        s.shot(f"701-{tag}-3-cancelled")
        go_on()
        s.wait_for(lambda: up().get("busy") is False, 20)
        s.click_text("Clear")
        check(s.wait_for(lambda: not up().get("total") and not up().get("left_out"), 10), f"{tag} 3: Clear puts it away", up())
        stay[0] = False


if __name__ == "__main__":
    main("firefox" if "firefox" in sys.argv[1:] else os.environ.get("SBK_BROWSER") or "chromium", "light" if "light" in sys.argv[1:] else "dark")
    print("FAILED: " + "; ".join(FAILS) if FAILS else "ALL PASS", flush=True)
    sys.exit(1 if FAILS else 0)
