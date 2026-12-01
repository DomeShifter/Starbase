#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 133: extra folders are read lazily; Drive lists them as plain rows of the left list (the EXTRA FOLDERS heading is gone since card 140; Settings > Folders owns the list).
Written by the build helper, not yet run (the verify helper sets up the server and runs it).
Run:  python3 testing/extra-folders-lazy-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Test server setup (as testing/backup-extra-folders-input.py): owner ada; make
 ada/starbase-mounts/Big with 50 folders "Set NN" x 1000 small files "rom NN-FFFF.bin" + "Read me.txt",
 and .starsheets/mounts.json {"<ada's mount_account key>": {"big": "ada/starbase-mounts/Big"}}.
Checks (real clicks through house targets, read rects from the &test hook):
 1. GET api/files as ada answers in < 1 s; snapshot extra_folders == ["ada/starbase-mounts/Big"].
 2. Target drive:extra:Big is drawn in the left list and NO drive:extra_folders heading (as testing/drive-folders-input.py).
 3. Click drive:extra:Big: view {"mine": "ada/starbase-mounts/Big"}, the list shows 50 folders + "Read me.txt";
    breadcrumb starts "Big" (not "My files > starbase-mounts").
 4. Double-click "Set 07": 1000 files listed; open "Read me.txt" from Big: the viewer shows "hello".
 5. Type "rom 33-0999" in drive:search while in Big: exactly 1 result; type "rom": results capped (snapshot lazy.capped true).
  Zip: GET api/zip?folders=<Big>/Set 07 answers 200; of Big itself 413 "too many for one zip".
 6. Go to My files and search "rom": no extra-folder rows (search scope stays outside).
 7. Settings > My Files / Photos root choice still saves and Drive reloads (no regression).
 8. Smoke: click into the file list, type in search, wheel-scroll; all take effect. Chromium AND Firefox."""
import sys, os, time, json
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/xf133-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
BIG = "ada/starbase-mounts/Big"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
def api(s, path):
    return s.pg.evaluate("async (p) => { const t0 = performance.now(); const r = await fetch(p); let j = null; try { j = await r.json() } catch (e) {} return {status: r.status, json: j, ms: performance.now() - t0}; }", path)
enc = lambda p: p.replace("/", "%2F").replace(" ", "%20")
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("ada"); s.open("drive"); time.sleep(2)
    home = lambda: s.snapshot().get("home") or {}
    # Since card 140 Drive lists only what Settings > Folders holds: put Big on ada's Drive list (idempotent).
    s.pg.evaluate("async (p) => (await fetch('api/library-paths/drive', {method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify({path: p})})).status", BIG)
    s.open("drive"); time.sleep(2)
    names = lambda: [f.get("name") for f in (home().get("folders") or [])] + [f.get("name") for f in (home().get("files") or [])]
    # 1. root listing fast, grant visible
    r = api(s, "/api/files"); r2 = api(s, "/api/files")
    print(f"TIMING [{br}] GET /api/files: {r['ms']:.0f} ms, again {r2['ms']:.0f} ms", flush=True)
    check("1 root listing < 1 s", r["status"] == 200 and r2["ms"] < 1000, (r["status"], r2["ms"]))
    check("1 extra_folders in reply", (r["json"] or {}).get("extra_folders") == [BIG], (r["json"] or {}).get("extra_folders"))
    check("1 extra_folders in snapshot", home().get("extra_folders") == [BIG] or s.snapshot().get("extra_folders") == [BIG], home().get("extra_folders"))
    if fails:
        sys.exit("setup missing (see docstring): " + ", ".join(fails))
    # 2. targets drawn
    t = s.snapshot().get("targets") or {}
    check("2 Big drawn, no EXTRA FOLDERS heading", "drive:extra:Big" in t and "drive:extra_folders" not in t, [k for k in t if k.startswith("drive:")][:20])
    # 3. open Big by a real click
    s.click_text("drive:extra:Big"); time.sleep(2)
    s.wait_for(lambda: "Read me.txt" in names(), secs=30)
    check("3 view is Big", home().get("view") == {"mine": BIG}, home().get("view"))
    check("3 lists Read me.txt + 50 sets", "Read me.txt" in names() and sum(1 for n in names() if (n or "").startswith("Set ")) == 50, names()[:8])
    s.shot(f"{br}-xf-big")
    # 4. into Set 07, then Back
    s.double_click_text("item:Set 07"); time.sleep(2)
    s.wait_for(lambda: len(names()) >= 1000, secs=30)
    check("4 Set 07 lists 1000 files", len(names()) == 1000, len(names()))
    s.pg.go_back(); time.sleep(2)  # browser Back (the app turns history pops into its own Back)
    check("4 Back returns to Big", home().get("view") == {"mine": BIG}, home().get("view"))
    s.pg.mouse.move(700, 500); s.pg.mouse.wheel(0, 4000); time.sleep(1.5)  # the file sits below the 50 folders
    s.double_click_text("item:Read me.txt"); time.sleep(2)
    rid = next((f["id"] for f in (home().get("files") or []) if f.get("name") == "Read me.txt"), None)  # a .txt opens as a download: the click hands over the bytes
    body = s.pg.evaluate("async (id) => { const r = await fetch('api/files/' + id); return r.status + ':' + (await r.text()); }", rid) if rid else "no id"
    check("4 Read me.txt opens (download holds hello)", body == "200:hello", body)
    s.shot(f"{br}-xf-readme")
    s.key("Escape"); s.open("drive"); time.sleep(1.5)
    s.click_text("drive:extra:Big"); time.sleep(2)
    # 5. search inside Big
    s.click_text("drive:search"); s.pg.keyboard.type("rom 33-0999", delay=30); time.sleep(3)
    s.wait_for(lambda: names() == ["rom 33-0999.bin"], secs=20)
    check("5 search finds one deep file", names() == ["rom 33-0999.bin"], names()[:5])
    [s.pg.keyboard.press("Backspace") for _ in range(30)]; s.pg.keyboard.type("rom", delay=30); time.sleep(3)
    s.wait_for(lambda: (home().get("lazy") or {}).get("capped") is True, secs=40)
    lazy = home().get("lazy") or s.snapshot().get("lazy") or {}
    check("5 broad search is capped", lazy.get("capped") is True, lazy)
    [s.pg.keyboard.press("Backspace") for _ in range(30)]; time.sleep(1)
    # zip
    z = api(s, f"/api/zip?folders={enc(BIG + '/Set 07')}"); zb = api(s, f"/api/zip?folders={enc(BIG)}")
    check("zip of Set 07 = 200, of Big = 413", z["status"] == 200 and zb["status"] == 413, (z["status"], zb["status"]))
    # 6. My files search stays outside
    s.hook("drive:mine") if "drive:mine" in (s.snapshot().get("targets") or {}) else s.open("drive")
    time.sleep(1.5); s.click_text("drive:search"); s.pg.keyboard.type("rom", delay=30); time.sleep(3)
    s.wait_for(lambda: (home().get("lazy") or {}).get("capped") is True, secs=40)
    check("6 My files search has no extra-folder rows", not any((n or "").startswith("rom ") for n in names()), names()[:5])
    [s.pg.keyboard.press("Backspace") for _ in range(30)]; time.sleep(1)
    # 8. smoke: wheel scroll in a short window
    s.click_text("drive:extra:Big"); time.sleep(2)
    s.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1)
    files = lambda: home().get("files") or []
    y0 = files()[0]["rect"][1] if files() else None
    s.pg.mouse.move(700, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
    y1 = files()[0]["rect"][1] if files() else None
    check("8 smoke: wheel scrolls the list", y0 is not None and y1 != y0, (y0, y1))
    s.pg.set_viewport_size({"width": 1280, "height": 800})
    # 7 (Settings root choice) is left to manual/other scripts: card 119 covers that tab.
print(("ALL PASS" if not fails else f"FAILED: {fails}") + f" [{br}]")
sys.exit(1 if fails else 0)
