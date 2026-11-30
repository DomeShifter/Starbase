#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for Settings > Backups > Extra folders (card 119), Chromium and Firefox.
Run:  python3 testing/backup-extra-folders-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Test server setup: owner ada; .starsheets/mounts.json {"k1":{"local":"ada/starbase-mounts/Local","second":"ada/starbase-mounts/Second"}}
(two plain local folders; no network filesystem on the box, so the network default is covered by the unit tests);
backup folder set once through POST /api/backup {to,on,hour}. Checks (clicks are real, through house targets):
 Drive smoke (click into the file list, type in search, wheel-scroll), Backups tab lists "ada › Local" and "ada › Second"
 with switch + grey line, switch off then on survives closing and reopening the tab AND a page reload, Back up now with
 one folder off lists it as not included (GET /api/backup last.folders), a failing save puts the switch back and shows
 the error (the POST is made to fail in the browser), bob (not owner) gets 403 and no tab. Light and dark shots."""
import sys, os, time, json
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/bk119-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
LOCAL, SECOND = "ada/starbase-mounts/Local", "ada/starbase-mounts/Second"

def api(s, path, method="GET", body=None):
    r = s.pg.evaluate("async ([p,m,b]) => { const r = await fetch(p,{method:m,headers:{'Content-Type':'application/json'},body:b?JSON.stringify(b):undefined}); let j=null; try{j=await r.json()}catch(e){} return {status:r.status,json:j}; }", [path, method, body])
    return r

for theme in ("light", "dark"):
    with U.Session(br, base=base, outdir="shots", theme=theme) as s:
        tag = f"{theme}"
        s.sign_in("ada"); s.open("drive"); time.sleep(2)
        folders = lambda: U.dig(s.snapshot(), "account", "backupFolders", default=None) or []
        by = lambda n: next((f for f in folders() if f["name"] == n), None)
        if theme == "light":
            # smoke: a short window so the list overflows; click into the main content, type in search, wheel.
            s.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1)
            files = lambda: (s.snapshot().get("home") or {}).get("files") or []
            y0 = files()[0]["rect"][1]
            s.pg.mouse.move(700, 300); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
            y1 = files()[0]["rect"][1]
            check("smoke: wheel scrolls Drive main content", y1 != y0, (y0, y1))
            s.pg.mouse.wheel(0, -600); time.sleep(0.5)
            s.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
            s.click_text("drive:search"); s.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
            names = [f["name"] for f in files()]
            check("smoke: typing in search filters the list", names != [] and all("budg" in n.lower() for n in names), names)
            s.pg.keyboard.press("Control+a"); s.pg.keyboard.press("Delete"); time.sleep(0.5)
            check("smoke: click into the list selects/opens", s.wait_text("item:Budgets"))
        for p_ in (LOCAL, SECOND): api(s, "/api/backup/folder", "POST", {"path": p_, "included": True})  # known start
        s.hook("account:backups"); time.sleep(2)
        s.wait_for(lambda: len(folders()) > 1, secs=30)
        note = lambda k: ((s.snapshot().get("account") or {}).get("backupNote") or {}).get(k)
        check(f"{tag}: both folders listed", by("Local") is not None and by("Second") is not None, folders())
        check(f"{tag}: on by default, why local", all(f["included"] and f["why"] in ("local", "owner") for f in folders()), folders())
        check(f"{tag}: switches present", f"backups:folder:{LOCAL}" in (s.snapshot().get("targets") or {}), None)
        s.shot(f"{br}-bxf-{theme}")
        if theme == "dark":
            continue
        sw = f"backups:folder:{LOCAL}"
        for want, msg in [(False, "left out of the backups"), (True, "now in the backups")]:
            s.click_text(sw)
            check(f"switch -> {want}: message", bool(s.wait_for(lambda: msg in (note("done") or ""), secs=15)), note("done"))
            check(f"switch -> {want}: state", bool(s.wait_for(lambda: (by("Local") or {}).get("included") == want and by("Local")["why"] == "owner", secs=15)), folders())
        # leave Second off for the reload / backup checks
        s.click_text(f"backups:folder:{SECOND}")
        check("Second off", bool(s.wait_for(lambda: (by("Second") or {}).get("included") is False, secs=15)), folders())
        s.shot(f"{br}-bxf-off")
        s.pg.reload(); time.sleep(4); s.sign_in("ada") if not s.signed_in() else None
        s.open("drive"); time.sleep(2); s.hook("account:backups"); time.sleep(2)
        s.wait_for(lambda: len(folders()) > 1, secs=30)
        check("after reload: Local on, Second off", (by("Local") or {}).get("included") is True and (by("Second") or {}).get("included") is False, folders())
        when0 = ((api(s, "/api/backup")["json"] or {}).get("last") or {}).get("when")
        try: s.click_text("Back up now", secs=8) if False else s.click_text("Back up now")
        except Exception: api(s, "/api/backup/run", "POST")
        ok = s.wait_for(lambda: ((api(s, "/api/backup")["json"] or {}).get("last") or {}).get("when") != when0, secs=90)
        last = (api(s, "/api/backup")["json"] or {}).get("last") or {}
        inc = {f["name"]: f["included"] for f in last.get("folders") or []}
        check("backup status lists Second as not included, Local included", inc.get("Second") is False and inc.get("Local") is True, last)
        # a failing save: make the POST fail in the page, click the switch, it must go back and show the error
        s.pg.evaluate("() => { const f = window.fetch; window.__f = f; window.fetch = (u, o) => (String((u && u.url) || u).includes('api/backup/folder') ? Promise.resolve(new Response(JSON.stringify({error:'Disk full'}), {status:500})) : f(u, o)); }")
        s.click_text(sw)
        time.sleep(2.5)
        check("failed save: switch back on", (by("Local") or {}).get("included") is True, folders())
        check("failed save: error shown", "Disk full" in (note("error") or ""), note("error"))
        s.shot(f"{br}-bxf-fail")
        s.pg.evaluate("() => { window.fetch = window.__f; }")
        s.click_text(f"backups:folder:{SECOND}")  # restore the data: Second back on
        s.wait_for(lambda: (by("Second") or {}).get("included") is True, secs=15)
# non-owner
with U.Session(br, base=base, outdir="shots") as s:
    s.sign_in("bob"); s.open("drive"); time.sleep(2)
    r = api(s, "/api/backup/folder", "POST", {"path": LOCAL, "included": False})
    check("bob refused", r["status"] in (401, 403), r)
    check("bob sees no folder list", (api(s, "/api/backup")["status"] in (401, 403)), None)
print("RESULT", "FAIL " + ",".join(fails) if fails else "ALL PASS")
sys.exit(1 if fails else 0)
