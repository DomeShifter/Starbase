#!/usr/bin/env python3
"""Card 273 real input: Drive still works normally on a big library now that the server keeps the
file list as shared bytes, one build at a time (server-only change; this checks nothing broke).

Usage: python3 testing/card273_big_library_input.py --testn N [--browser chromium|firefox] [--shots DIR]
(ships itself + ~/.claude/tools/starbase_ui.py to the build box and runs there; start the server with
TESTN=N starsheets-testserver.sh up first. It seeds what it needs itself: a run folder with 80 files
through the API; on a server that already holds a big library (card 273 bench: ~46k files) the
same steps run against it.)

Checks, each PASS/FAIL:
  1. Drive opens and the list shows (home.loading false, files or folders listed).
  2. Smoke: open the run folder, click into the list, wheel-scroll moves the rows, typing into
     search shows the text in home.search.
  3. Upload file x3 from the New menu: each shows in the list.
  4. New folder: one more folder in home.folders.
"""
import json, os, sys, time, urllib.request, http.cookiejar, urllib.parse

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
        # Seed through the API (same calls the card 271/273 bench uses): a run folder with 80 files.
        jar = http.cookiejar.CookieJar()
        op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
        def call(method, path, data=None, ct="application/json"):
            r = urllib.request.Request(f"{s.base}/{path}", data=data, method=method, headers={"Content-Type": ct, "Origin": s.base})
            return json.loads(op.open(r, timeout=120).read() or b"null")
        call("POST", "api/login", json.dumps({"username": "ada", "password": "adapassword"}).encode())
        run = f"c273run{stamp}"
        folder = call("POST", f"api/folders?path=ada&name={run}")["path"]
        for i in range(80):
            call("POST", f"api/files?folder={urllib.parse.quote(folder)}&name=row{i:03}.txt&as_is=1", f"r{i}".encode(), "application/octet-stream")
        total = call("GET", "api/files")
        print(br, f"note: whole list {len(total.get('files', []))} files, {len(total.get('folders', []))} folders", flush=True)

        targets = lambda: s.snapshot().get("targets") or {}
        names = lambda: [f["name"] for f in (s.snapshot("home.files") or [])]
        fset = lambda: {(f.get("path") or f.get("name")) if isinstance(f, dict) else str(f) for f in (s.snapshot("home.folders") or [])}

        s.sign_in("ada")
        s.open("drive")
        ok = s.wait_for(lambda: s.snapshot("home.loading") is False and (names() or fset()), secs=60)
        check("1 Drive list shows", bool(ok), f"files {len(names())} folders {len(fset())}")
        s.shot(f"{br}-1-drive")

        # 2. Smoke inside the run folder.
        s.double_click_text("item:" + run)
        ok = s.wait_for(lambda: "row000.txt" in names() and len(names()) >= 80, secs=30)
        check("2 opened the run folder", bool(ok), f"rows={len(names())}")
        rect0 = lambda: next((f.get("rect") for f in (s.snapshot("home.files") or []) if f["name"] == "row000.txt"), None)
        before = rect0() or [600, 300]
        x, y = before[0] + 40, before[1] + 6
        s.click_xy(x, y)
        check("2 click into the list", "row000.txt" in names(), f"rows={len(names())}")
        ox, oy = s.origin()
        s.pg.mouse.move(ox + x, oy + y)
        for _ in range(3):
            s.pg.mouse.wheel(0, 400)
            time.sleep(0.3)
        got = s.wait_for(lambda: (rect0() or [0, 1e9])[1] < before[1] - 50 or rect0() is None, secs=5)
        check("2 wheel scrolls the list", bool(got), f"row000 rect {before} -> {rect0()}")
        s.shot(f"{br}-2-scrolled")
        s.click_text("drive:search")
        s.pg.keyboard.type("row07", delay=40)
        got = s.wait_for(lambda: "row07" in json.dumps(s.snapshot("home.search")), secs=10)
        check("2 typing reaches search", bool(got), json.dumps(s.snapshot("home.search"))[:120])
        s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Backspace"); s.key("Escape")

        # 3. Upload three files from the New menu; each shows.
        for i in range(3):
            path = f"/tmp/c273up-{stamp}-{i}.txt"
            open(path, "w").write(f"upload {i}")
            ready = lambda: "Upload file" in targets()  # no home.new.menu_open hook on this branch: the item target is the open menu

            def open_menu():
                # as new-button-input.py / card276: real click, then confirm the menu is still open 1.5 s later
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

            sent = False
            for _try in range(3):
                check(f"3 the New menu opens ({i})", open_menu(), "")
                try:
                    s.upload(path, target="Upload file", attempts=1)
                    sent = True
                    break
                except AssertionError as e:
                    print(br, f"note: upload try {_try + 1} failed: {e}", flush=True)
            check(f"3 file chooser got {os.path.basename(path)}", sent, "")
            on_server = lambda: any(f.get("name") == os.path.basename(path) for f in call("GET", "api/files").get("files", []))
            # the upload REQUEST must reach the server first (API listing), so a script failure cannot look like a cache bug
            reached = s.wait_for(on_server, secs=30)
            check(f"3 upload request reached the server ({os.path.basename(path)})", bool(reached), "")
            _t0 = time.time()
            got = s.wait_for(lambda: os.path.basename(path) in names(), secs=150)
            print("upload shows after", round(time.time() - _t0, 1), "s", flush=True)
            check(f"3 upload {os.path.basename(path)} shows", bool(got))
            if not got:
                print("DEBUG", len(names()), s.snapshot("home.loading"), flush=True); s.shot(f"{br}-3-fail{i}")
        s.shot(f"{br}-3-uploaded")

        # 4. New folder.
        folders0 = fset()
        if "New folder" not in targets():
            s.click_text("New")
            s.wait_for(lambda: "New folder" in targets(), secs=10)
        t = time.time()
        s.click_text("New folder")
        got = s.wait_for(lambda: len(fset() - folders0) >= 1, secs=20)
        check("4 New folder", bool(got), f"in {time.time() - t:.1f}s, new {sorted(fset() - folders0)}")
        s.key("Escape")
        s.shot(f"{br}-4-new-folder")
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
    sys.exit(starbase_ui.ship_and_run(__file__, a, rd="/tmp/card273-input", pyname="p.py", shots_to=shots))
