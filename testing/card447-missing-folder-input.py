#!/usr/bin/env python3
"""Real clicks for card 447: a server folder the page still calls "Missing" is back. Chromium + Firefox.
Run once per browser with the shared browser kit (--browser chromium|firefox, on the server the kit started).
The folder is really mounted; only the page's list is made old (its answer says mounted: false), as after a NAS restart.
Checks: Remove asks first and sends nothing; Cancel keeps everything; Remove again + yes is refused by the server (409), nobody
loses the folder, the page says it is back and shows the ordinary row (Share...). On the version before card 447 the
first click removes it for everyone: "Remove asks first" fails there."""
import argparse
import json
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session  # noqa: E402

NEEDS = {"binds": ["ada/starbase-mounts/Work"]}
PATH = "ada/starbase-mounts/Work"
FETCH = """async ([m, p, b]) => { const r = await fetch(p, {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, base=os.environ.get("SBK_BASE"), outdir=os.environ.get("SBK_SHOTS", "shots")) as s:
        s.sign_in("ada"); s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        got = call("POST", "api/server-folders", {"path": PATH, "to": "ada", "access": "change"})
        assert got[0] == 200, ("the folder could not be given", got)
        old, asked, answers = [True], [0], []

        def stale(route):
            if route.request.method != "GET" or not old[0]:
                return route.continue_()
            r = route.fetch(); v = r.json(); asked[0] += 1
            for f in v["folders"]:
                f["mounted"] = f["mounted"] and f["path"] != PATH
            route.fulfill(response=r, body=json.dumps(v))

        s.pg.route("**/api/server-folders", stale)
        s.pg.on("response", lambda r: answers.append(r.status) if r.request.method == "DELETE" and r.url.endswith("/api/server-folders") else None)
        has = lambda: next((f["accounts"] for f in call("GET", "api/server-folders", None)[1]["folders"] if f["path"] == PATH), [])  # noqa: E731
        row = f"settings:folders:server:row:{PATH}"
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("appearance:now"), secs=15), ("Settings did not open", sorted(tg())[:60], s.shot(f"{browser}-stuck"))
        s.click_text("Folders"); time.sleep(1.5)
        s.click_text("settings:folders:jump:1"); time.sleep(1)
        assert asked[0] and s.wait_for(lambda: tg().get(f"{row}:remove"), secs=8), "the row does not say Missing: this run sees nothing"
        s.click_text(f"{row}:remove"); time.sleep(1.5)
        ok("Remove asks first", tg().get(f"{row}:confirm") and answers == [] and "ada" in has(), (answers, has()))
        s.shot(f"{browser}-asks")
        if not fails:
            s.click_text(f"{row}:cancel"); time.sleep(1)
            ok("Cancel keeps everything", not tg().get(f"{row}:confirm") and answers == [] and "ada" in has(), answers)
            s.click_text(f"{row}:remove"); time.sleep(1)
            old[0] = False  # from here the page hears the truth
            s.click_text(f"{row}:confirm")
            ok("the server refuses", s.wait_for(lambda: answers == [409], secs=8), answers)
            ok("nobody lost the folder", "ada" in has(), has())
            ok("the row is an ordinary one again", s.wait_for(lambda: tg().get(f"{row}:share") and not tg().get(f"{row}:remove"), secs=8))
            s.shot(f"{browser}-back")
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--browser", choices=["chromium", "firefox"], default=os.environ.get("SBK_BROWSER", "chromium"))
    passed = check(ap.parse_args().browser)
    print("ALL PASS" if passed else "SOME FAILED", flush=True)
    sys.exit(0 if passed else 1)
