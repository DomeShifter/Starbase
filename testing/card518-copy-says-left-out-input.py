#!/usr/bin/env python3
"""Card 518: after a copy, Drive says how many of my locked pictures were left out. Real input, Chromium + Firefox.

Run:  python3 testing/card518-copy-says-left-out-input.py --testn N [--browser chromium|firefox]

By API: folders with a document and small made-up pictures, some of them moved to Locked. Then by hand:
right-click > Copy (two folders together: Ctrl-click), open the folder Other, Ctrl+V.
 1. nothing locked: copied, and nothing is said
 2. one locked picture; two folders with 2 + 1: added up; it stays, and its x closes it
 3. a folder of 17 MB (runs as a job): on its card and in the message
 4. Download of a folder: refused (the 503 is made here, with the server's words) = said in the page; allowed = a zip arrives
 5. the list of locked pictures damaged on the test server's disk: neither copy is made, small or big, and the server's reason is shown
Pictures: <browser>-message-<look>-<width>.png, light and dark, 1280 and 640 wide.
"""
import argparse
import os
import sys
import urllib.parse
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, click_target, context_menu, home, select_items, ship_and_run, targets  # noqa: E402

WHY = "This folder can't be downloaded right now: Starbase couldn't read which pictures are locked. Try again in a moment."
UNKNOWN = "Pictures can't be shown right now: Starbase couldn't read which ones are locked. Try again in a moment."
FETCH = """async ([path, body]) => {
  const r = await fetch(path, {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body)});
  return [r.status, await r.text()];
}"""
bad = []


def words(n):
    return "1 locked picture was left out. It stays in Locked." if n == 1 else f"{n} locked pictures were left out. They stay in Locked."


def check(ok, what, detail=""):
    print(f"{'PASS' if ok else 'FAIL'} {what}{'' if ok else f' ({str(detail)[:300]})'}", flush=True)
    if not ok:
        bad.append(what)


def run(browser, testn):
    with Session(browser, testn=testn) as s:
        note = lambda: home(s).get("note")  # noqa: E731

        def put(folder, name, data):
            q = urllib.parse.urlencode({"folder": folder, "name": name, "as_is": 1})
            r = s.pg.request.post(f"{s.base}/api/files?{q}", data=data)
            s.need(r.ok, f"{name} is there", r.status)
            return r.json()["id"]

        def make(name, pictures, locked, size=20):
            path = s.new_folder(name, parent=top)
            put(path, "plan.txt", b"x" * size)
            ids = [put(path, f"p{i}.png", open(s.unique_image(f"{name}{i}"), "rb").read()) for i in range(pictures)]
            if locked:
                st, text = s.pg.evaluate(FETCH, ["api/photos/locked/add", {"files": ids[:locked]}])
                s.need(st == 200, f"{locked} in Locked", text)
            return path.rsplit("/", 1)[1]

        def go(path):
            s.hook("home:folder", path=path)
            s.hook("home:refresh")

        def copy(names):
            go(top)
            s.need(s.wait_for(lambda: all("item:" + n in targets(s) for n in names)), "the folders are listed")
            select_items(s, names)
            context_menu(s, names[0], "Copy")
            go(other)
            s.pg.wait_for_timeout(1500)
            s.key("ctrl+v")

        def arrived(name):
            return s.wait_for(lambda: "item:" + name in targets(s), secs=60)

        with s.setup():
            s.sign_in("ada")
            s.open("drive")
            top = s.new_folder("Copies")
            other = s.new_folder("Other", parent=top)
            none, one = make("None", 1, 0), make("One", 2, 1)
            a, b = make("A", 3, 2), make("B", 2, 1)
            big = make("Big", 4, 3, size=17 << 20)

        copy([none])
        check(arrived(none), "a folder with nothing locked is copied")
        s.pg.wait_for_timeout(2000)
        check(not note(), "and nothing is said", note())

        copy([one])
        check(s.wait_for(lambda: note() == words(1), secs=20), "one locked picture: said", note())
        click_target(s, "message-bar:close")
        check(s.wait_for(lambda: not note(), secs=5), "its x closes it", note())

        copy([a, b])
        check(s.wait_for(lambda: note() == words(3), secs=20), "two folders together: added up", note())
        s.pg.wait_for_timeout(12000)
        check(note() == words(3), "it is still there after 12 s", note())
        for look in ("light", "dark"):
            s.ensure_theme(look == "dark")  # loads the page again
            for i, width in enumerate((1280, 640)):
                s.pg.set_viewport_size({"width": 1280, "height": 800})
                copy([a, b])
                s.need(s.wait_for(lambda: note() == words(3 * (i + 1)), secs=20), f"the message for the picture, {look} {width}", note())
                s.pg.set_viewport_size({"width": width, "height": 800})
                s.pg.wait_for_timeout(1500)
                s.shot(f"{browser}-message-{look}-{width}")
        s.pg.set_viewport_size({"width": 1280, "height": 800})
        s.pg.wait_for_timeout(1000)
        click_target(s, "message-bar:close")

        copy([big])
        check(s.wait_for(lambda: note() == words(3), secs=60, every=0.2), "a copy that ran as a job: said", note())
        s.shot(f"{browser}-job")
        card = home(s).get("bigMove")
        check(words(3) in str((card or {}).get("detail")), "and it stands on its card", card)

        go(top)
        s.need(s.wait_for(lambda: "item:" + a in targets(s)), "back in the folder")
        s.pg.route("**/api/zip", lambda r: r.fulfill(status=503, json={"error": WHY}))
        context_menu(s, a, "Download")
        check(s.wait_for(lambda: home(s).get("error") == WHY, secs=15), "a refused download says why", home(s).get("error"))
        s.shot(f"{browser}-download-refused")
        s.pg.unroute("**/api/zip")
        with s.pg.expect_download(timeout=30000) as got:
            context_menu(s, a, "Download")
        check(got.value.suggested_filename == f"{a}.zip", "an allowed one arrives", got.value.suggested_filename)

        # The script runs beside the test server, whose folder this is.
        found = list(Path(f"/srv/build/testdata/sstest{testn}/data").glob(".*/locked.json"))
        s.need(len(found) == 1, "the test server's list of locked pictures", found)
        empty = s.new_folder("Empty", parent=top)
        good = found[0].read_bytes()
        try:
            found[0].write_bytes(b"{")
            for name, where in ((a, "error"), (big, "bigMessage")):
                go(top)
                s.need(s.wait_for(lambda: "item:" + name in targets(s)), "back in the folder")
                select_items(s, [name])
                context_menu(s, name, "Copy")
                go(empty)
                s.pg.wait_for_timeout(1500)
                s.key("ctrl+v")
                said = s.wait_for(lambda: UNKNOWN in str(home(s).get(where)), secs=60)
                check(said, f"the list can't be read: refused with the reason ({where})", home(s).get(where))
                s.shot(f"{browser}-refused-{where}")
                go(empty)
                s.pg.wait_for_timeout(1500)
                check("item:" + name not in targets(s), "and nothing was copied")
        finally:
            found[0].write_bytes(good)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        os.environ["BOX"] = "ct105"  # step 5 damages a file of the test server, so it runs beside it
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card518-copy-says-left-out"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card518-copy", env="set -o pipefail &&", shots_to=shots))
    for name in [args.browser] if args.browser else ["chromium", "firefox"]:
        run(name, args.testn)
    print("FAIL" if bad else "PASS")
    sys.exit(1 if bad else 0)
