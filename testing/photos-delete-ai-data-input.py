#!/usr/bin/env python3
"""Settings > Photos "Delete all face data…" / "Delete all AI tags…" (card 147), real clicks.

Account menu (right-click avatar) > Settings > Photos. For faces, then tags:
  1. click the row button, the confirm opens; Cancel: the data is still there (counts unchanged);
  2. click it again; if the owner checkbox is there, tick "For everyone on this server"; Delete:
     snackbar "... deleted", People list / tag count empty, and (for everyone) the switch shows off.
Needs face and tag data on the server first (faces + tags models on, a seeded set scanned).
Counts are compared with a baseline read first; a baseline of 0 is a FAIL (nothing tested).
Run: testing/photos-delete-ai-data-input.py --testn N [--user ada]
"""
import argparse
import os
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def check(browser, testn, user):
    with Session(browser, testn=testn) as s:
        s.sign_in(user)
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        forget = lambda: (s.snapshot("account.photosForget") or {})  # noqa: E731

        def people():
            v = call("GET", "api/photos/people", None)[1] or {}
            return len(v.get("people") or []) + int(v.get("groups_total") or len(v.get("groups") or []))

        def tags():
            p = (call("GET", "api/photos/tags", None)[1] or {}).get("progress") or {}
            return int(p.get("tags", p.get("n", 0)) or 0)

        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("settings:dark"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        ok = True
        for kind, count, path in (("faces", people, "api/photos/faces"), ("tags", tags, "api/photos/tags")):
            row, conf = f"settings:photos:delete-{kind}", f"settings:photos:delete-{kind}-confirm"
            assert s.wait_for(lambda: tg(row), secs=10), f"{row} missing"
            before = count()
            print(f"{browser} {kind}: before={before}")
            if before == 0:
                print(f"FAIL {kind}: nothing to delete (seed + scan first)")
                ok = False
                continue
            s.click_text(row)
            assert s.wait_for(lambda: tg(f"{conf}:cancel") and (forget().get("ask") or {}).get("kind") == kind, secs=6), "no confirm"
            s.shot(f"{browser}-{kind}-confirm")
            s.click_text(f"{conf}:cancel")
            assert s.wait_for(lambda: not forget().get("ask"), secs=6), "Cancel did not close"
            after_cancel = count()
            ok &= after_cancel == before
            print(f"{browser} {kind}: after Cancel={after_cancel} (want {before})")
            s.click_text(row)
            assert s.wait_for(lambda: tg(f"{conf}:ok"), secs=6), "no confirm (2)"
            everyone = bool(tg(f"{conf}:everyone"))
            if everyone:
                s.click_text(f"{conf}:everyone")
                assert s.wait_for(lambda: (forget().get("ask") or {}).get("everyone") is True, secs=4), "checkbox did not tick"
            s.click_text(f"{conf}:ok")
            assert s.wait_for(lambda: forget().get("said"), secs=20), "no snackbar state"
            after = count()
            on = (call("GET", path, None)[1] or {}).get("on")
            print(f"{browser} {kind}: after Delete={after} everyone={everyone} on={on} said={forget().get('said')}")
            ok &= after == 0 and (not everyone or on is False)
            s.shot(f"{browser}-{kind}-deleted")
        return ok


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--user", default="ada")
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-delete-ai-data"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-photos-delete-ai", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn, args.user) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
