#!/usr/bin/env python3
# Last updated: 2026-12-26
"""Real input for card 541: a newly ticked person gets a server folder as "Can view"; the others keep their access.
Run:  python3 testing/card541-new-tick-can-view-input.py --testn N
Test server: SSTEST_BINDS="ada/starbase-mounts/Work" (one server folder; ada is the owner, bob a member).
Every step is a click in Settings > Folders > Share, and the outcome is read back from the server."""
import argparse
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

NEEDS = {"binds": ["ada/starbase-mounts/Work"], "seed": None, "features": [], "users": ["ada", "bob"]}
PATH = "ada/starbase-mounts/Work"
FETCH = """async ([m, b]) => { const r = await fetch('api/server-folders', {method: m, headers: {'Content-Type': 'application/json'}, body: b === null ? undefined : JSON.stringify(b)}); return [r.status, await r.json().catch(() => null)]; }"""


def check(browser, testn):
    fails = []

    def ok(name, cond, d=""):
        print(("PASS " if cond else "FAIL ") + f"[{browser}] {name}" + ("" if cond else f" ({str(d)[:300]})"), flush=True)
        if not cond:
            fails.append(name)

    with Session(browser, testn=testn) as s:
        s.sign_in("ada"); s.open("drive"); time.sleep(1.5)
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda: s.snapshot("targets") or {}  # noqa: E731
        st = lambda: s.snapshot("account.folders") or {}  # noqa: E731

        def has():
            """username -> "change"/"view", as the server has it."""
            f = next(f for f in call("GET", None)[1]["folders"] if f["path"] == PATH)
            return {u: "view" if u in f["viewers"] else "change" for u in f["accounts"]}

        call("DELETE", {"path": PATH, "from": "bob"})
        assert call("POST", {"path": PATH, "to": "ada", "access": "change"})[0] == 200
        assert has() == {"ada": "change"}, has()
        sent = []
        s.pg.on("request", lambda r: sent.append((r.method, r.post_data)) if r.url.endswith("/api/server-folders") and r.method != "GET" else None)
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg().get("appearance:now"), secs=15), "Settings did not open"
        s.click_text("settings:tab:Folders")
        assert s.wait_for(lambda: tg().get("settings:folders:jump:1"), secs=8), "no Folders page"
        s.click_text("settings:folders:jump:1"); time.sleep(1.0)

        chosen = lambda: (st().get("picker") or {}).get("chosen")  # noqa: E731

        def share(*clicks):
            s.click_text(f"settings:folders:server:row:{PATH}:share")
            assert s.wait_for(lambda: tg().get("settings:folders:share:tick:bob"), secs=8), "the window did not open"
            for c in clicks:
                s.click_text(f"settings:folders:share:{c}"); time.sleep(0.6)

        def done():
            s.click_text("settings:folders:share:done")
            assert s.wait_for(lambda: chosen() is None, secs=8), "the window stayed open"
            time.sleep(1.5)

        share("tick:bob")
        ok("the window says Can view for the new tick", chosen() == {"ada": "change", "bob": "view"}, chosen())
        s.shot(f"{browser}-1-ticked")
        done()
        ok("the server has bob as Can view, ada unchanged", has() == {"ada": "change", "bob": "view"}, has())

        n = len(sent)
        share("tick:bob", "tick:ada")
        ok("both are unticked", chosen() == {}, chosen())
        for who in ("bob", "ada"):
            s.click_text(f"settings:folders:share:tick:{who}"); time.sleep(0.6)
        done()
        ok("untick and tick again: both keep their access, nothing is sent", has() == {"ada": "change", "bob": "view"} and len(sent) == n, (has(), sent[n:]))

        share("access:bob", "option:bob:change")
        done()
        ok("raised to Can change", has() == {"ada": "change", "bob": "change"} and len(sent) == n + 1, (has(), sent[n:]))
        call("DELETE", {"path": PATH, "from": "bob"})
    return not fails


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, required=True); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots/f541")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-f541", env="set -o pipefail &&", shots_to=shots))
    res = [check(b, a.testn) for b in ("chromium", "firefox")]
    print("ALL PASS" if all(res) else "SOME FAILED", flush=True)
    sys.exit(0 if all(res) else 1)
