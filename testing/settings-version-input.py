#!/usr/bin/env python3
# Last updated: 2026-11-30
"""Real input for card 134: settings that live on the server carry a version (two laptops).
Run:  python3 testing/settings-version-input.py http://<host>:<port> --browser chromium|firefox [--shots DIR]
Test server: owner ada, a backup folder set once (POST /api/backup {to,on,hour}). Two browser sessions = laptop A and B.
Checks: (1) B has Settings > Backups open; A changes the hour through the API; B regains focus (hook account:refocus; the
real window-focus path is the same code) -> B re-read (settingsSync.refreshes up) and the toast says "Changed on another
device". (2) B opens Settings, A changes the hour again, B (not refocused) clicks Save -> the save is refused: toast
"Changed on another device", settingsSync.conflicts == 1, and the server hour is still A's. (3) B clicks Save again
(now holding the fresh version) -> saved, no new conflict. (4) Same for "Your name and colour": A renames, B Save -> 409,
B's name field shows A's name."""
import sys, os, time, json
sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
import starbase_ui as U
args = sys.argv[1:]
if "--remote" not in args:
    sys.exit(U.ship_and_run(__file__, args, rd="/tmp/sv134-in", shots_to=(args[args.index("--shots") + 1] if "--shots" in args else None)))
base = next(a for a in args if a.startswith("http"))
br = args[args.index("--browser") + 1] if "--browser" in args else "chromium"
fails = []
def check(n, ok, d=""):
    print(("PASS " if ok else "FAIL ") + f"[{br}] {n}" + ("" if ok else f" ({str(d)[:400]})"), flush=True)
    if not ok: fails.append(n)
def api(s, path, method="GET", body=None, match=None):
    return s.pg.evaluate("async ([p,m,b,i]) => { const h={'Content-Type':'application/json'}; if(i) h['If-Match']=i; const r = await fetch(p,{method:m,headers:h,body:b?JSON.stringify(b):undefined}); let j=null; try{j=await r.json()}catch(e){} return {status:r.status,json:j}; }", [path, method, body, match])
sync = lambda s: U.dig(s.snapshot(), "account", "settingsSync", default={}) or {}
with U.Session(br, base=base, outdir="shots") as a, U.Session(br, base=base, outdir="shots") as b:
    for s in (a, b): s.sign_in("ada"); s.open("drive")
    time.sleep(2)
    cur = api(a, "/api/backup")["json"]; hour = (cur["hour"] + 3) % 24
    b.hook("account:backups"); b.wait_for(lambda: True, secs=3); time.sleep(2)
    r0 = sync(b).get("refreshes", 0)
    check("A saves with the current version", api(a, "/api/backup", "POST", {"to": cur["to"], "on": cur["on"], "hour": hour}, cur["version"])["status"] == 200)
    b.hook("account:refocus"); time.sleep(2)
    check("B re-read on focus", sync(b).get("refreshes", 0) > r0, sync(b))
    check("B says Changed on another device", "Changed on another device" in (sync(b).get("toast") or ""), sync(b))
    b.shot(f"{br}-sv-refocus")
    # (2) a window that did not re-read
    time.sleep(3)
    cur = api(a, "/api/backup")["json"]; hour2 = (cur["hour"] + 2) % 24
    api(a, "/api/backup", "POST", {"to": cur["to"], "on": cur["on"], "hour": hour2}, cur["version"])
    c0 = sync(b).get("conflicts", 0)
    b.click_text("Save"); time.sleep(2)
    check("B's stale Save is refused (409)", sync(b).get("conflicts", 0) == c0 + 1, sync(b))
    check("toast on refusal", "Changed on another device" in (sync(b).get("toast") or ""), sync(b))
    check("A's value kept", api(a, "/api/backup")["json"]["hour"] == hour2)
    time.sleep(3); b.click_text("Save"); time.sleep(2)
    check("B's second Save (fresh version) goes through", sync(b).get("conflicts", 0) == c0 + 1 and (b.snapshot().get("account", {}).get("backupNote") or {}).get("done"), b.snapshot().get("account", {}).get("backupNote"))
    # (4) account details
    b.hook("account:profile"); time.sleep(1.5)
    me = api(a, "/api/info")["json"]["user"]
    check("A renames", api(a, "/api/me", "POST", {"name": "Ada Two"}, me["version"])["status"] == 200)
    c1 = sync(b).get("conflicts", 0)
    b.click_text("Save"); time.sleep(2)
    check("B's stale name Save is refused", sync(b).get("conflicts", 0) == c1 + 1, sync(b))
    check("B now holds A's name", U.dig(b.snapshot(), "account", "user", "name") == "Ada Two", b.snapshot().get("account"))
    api(a, "/api/me", "POST", {"name": me["name"]}, api(a, "/api/info")["json"]["user"]["version"])
print("FAILS:", fails)
sys.exit(1 if fails else 0)
