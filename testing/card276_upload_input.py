#!/usr/bin/env python3
"""Card 276 real input: uploading 200 files into a big folder (46k-file library) works, every file
shows once, and Drive stays responsive (server change: an upload no longer rewrites the whole id
list and changed.json).

Usage: python3 testing/card276_upload_input.py --testn N [--browser chromium|firefox] [--shots DIR]
(ships itself + ~/.claude/tools/starbase_ui.py to the build box and runs there; start the server with
SEED=big46k TESTN=N starsheets-testserver.sh up first. Without the big seed it makes its own run
folder with 80 files through the API and uploads into that.)

Checks, each PASS/FAIL:
  1. Drive opens; the big folder (ada/bigseed, else the run folder) opens with its rows.
  2. Smoke: click into the list, wheel-scroll moves the rows, typing reaches the search box.
  3. Upload 200 files from the New menu in one go: the server lists each of them exactly once.
  4. Drive stays responsive: the New menu opens within 5 s after the burst; an uploaded file is in the list.
"""
import json, os, sys, time, urllib.request, urllib.parse, http.cookiejar


def remote(argv):
    from starbase_ui import Session
    br = argv[argv.index("--browser") + 1] if "--browser" in argv else "chromium"
    testn = int(argv[argv.index("--testn") + 1])
    stamp = int(time.time())
    fails = []

    def check(what, ok, detail=""):
        print(br, "PASS" if ok else "FAIL", what, detail, flush=True)
        if not ok:
            fails.append(what)

    with Session(br, testn=testn, outdir="shots") as s:
        jar = http.cookiejar.CookieJar()
        op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))

        def call(method, path, data=None, ct="application/json"):
            r = urllib.request.Request(f"{s.base}/{path}", data=data, method=method, headers={"Content-Type": ct, "Origin": s.base})
            return json.loads(op.open(r, timeout=120).read() or b"null")

        call("POST", "api/login", json.dumps({"username": "ada", "password": "adapassword"}).encode())
        every = call("GET", "api/files").get("files", [])
        if any(f.get("folder") == "ada/bigseed" for f in every):
            folder, item = "ada/bigseed", "bigseed"
        else:
            item = f"c276run{stamp}"
            folder = call("POST", f"api/folders?path=ada&name={item}")["path"]
            for i in range(80):
                call("POST", f"api/files?folder={urllib.parse.quote(folder)}&name=row{i:03}.txt&as_is=1", f"r{i}".encode(), "application/octet-stream")
        print(br, f"note: library {len(every)} files; uploading into {folder}", flush=True)

        targets = lambda: s.snapshot().get("targets") or {}
        names = lambda: [f["name"] for f in (s.snapshot("home.files") or [])]

        s.sign_in("ada")
        s.open("drive")
        ok = s.wait_for(lambda: s.snapshot("home.loading") is False, secs=90)
        check("1 Drive opens", bool(ok))
        s.double_click_text("item:" + item)
        ok = s.wait_for(lambda: len(names()) >= 50, secs=60)
        check("1 the big folder opens", bool(ok), f"rows={len(names())}")
        s.shot(f"{br}-1-folder")

        # 2. Smoke: click, wheel, type.
        first = names()[0] if names() else ""
        rect0 = lambda: next((f.get("rect") for f in (s.snapshot("home.files") or []) if f["name"] == first), None)
        before = rect0() or [600, 300]
        x, y = before[0] + 40, before[1] + 6
        s.click_xy(x, y)
        check("2 click into the list", len(names()) >= 50, f"rows={len(names())}")
        ox, oy = s.origin()
        s.pg.mouse.move(ox + x, oy + y)
        for _ in range(3):
            s.pg.mouse.wheel(0, 400)
            time.sleep(0.3)
        got = s.wait_for(lambda: (rect0() or [0, 1e9])[1] < before[1] - 50 or rect0() is None, secs=5)
        check("2 wheel scrolls the list", bool(got), f"{first} rect {before} -> {rect0()}")
        s.click_text("drive:search")
        s.pg.keyboard.type("c276", delay=40)
        got = s.wait_for(lambda: "c276" in json.dumps(s.snapshot("home.search")), secs=10)
        check("2 typing reaches search", bool(got), json.dumps(s.snapshot("home.search"))[:120])
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); s.key("Escape")

        # 3. 200 files in one upload.
        d = f"/tmp/c276up-{stamp}"
        os.makedirs(d, exist_ok=True)
        want = [s.unique(f"c276u{i:03}") + ".txt" for i in range(200)]
        paths = []
        for i, n in enumerate(want):
            p = os.path.join(d, n)
            open(p, "w").write(f"card 276 upload {stamp} {i}")
            paths.append(p)
        # Open "+ New" with real clicks, retrying as new-button-input.py does (one click right
        # after the search box closes can land before the bar is ready).
        ready = lambda: s.snapshot("home.new.menu_open") is True and "Upload file" in targets()

        def open_menu():
            # as new-button-input.py: real click, then confirm the menu is still open 1.5 s later
            for n in range(1, 4):
                if s.wait_for(ready, secs=1) and (time.sleep(1.5) or ready()):
                    return True
                s.click_text("New")
                if s.wait_for(ready, secs=4):
                    time.sleep(1.5)
                    if ready():
                        return True
                print(br, f"note: New menu try {n} failed", flush=True)
            return False
        t = time.time()
        sent = False
        for n in range(3):
            check("3 the New menu opens", open_menu(), "")
            try:
                s.upload(paths, target="Upload file", attempts=1)
                sent = True
                break
            except AssertionError as e:
                print(br, f"note: upload try {n + 1} failed: {e}", flush=True)
        check("3 the file chooser opened and got 200 files", sent, "")

        def listed():
            rows = [f["name"] for f in call("GET", "api/files").get("files", []) if f.get("folder") == folder]
            return [rows.count(n) for n in want]

        counts = []
        for _ in range(60):
            counts = listed()
            if all(c >= 1 for c in counts):
                break
            time.sleep(5)
        check("3 all 200 uploaded files listed exactly once", counts and all(c == 1 for c in counts),
              f"in {time.time() - t:.0f}s: listed {sum(1 for c in counts if c)} of 200, twice {sum(1 for c in counts if c > 1)}")

        # 4. Responsive after the burst.
        s.key("Escape")
        t = time.time()
        s.click_text("New")
        got = s.wait_for(lambda: "New folder" in targets(), secs=5)
        check("4 New menu opens within 5 s after the burst", bool(got), f"{time.time() - t:.1f}s")
        s.key("Escape")
        got = s.wait_for(lambda: any(n in names() for n in want), secs=60)
        check("4 an uploaded file shows in the list", bool(got))
        s.shot(f"{br}-4-after-upload")
    print(br, "PASS" if not fails else f"FAIL: {fails}", flush=True)
    sys.exit(0 if not fails else 1)


if __name__ == "__main__":
    if "--remote" in sys.argv:
        remote(sys.argv)
    sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
    import starbase_ui
    a = sys.argv[1:]
    shots = None
    if "--shots" in a:
        i = a.index("--shots"); shots = a[i + 1]; a = a[:i] + a[i + 2:]
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/card276-input", pyname="p.py", shots_to=shots))
