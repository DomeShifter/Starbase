#!/usr/bin/env python3
"""Real input, card #31 step 5: a non-owner (bob) sees AI tags greyed (account.aiTags.canToggle false)."""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


def check(browser, testn):
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("bob")
        s.open("drive")
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        st = lambda: (s.snapshot("account.aiTags") or {})  # noqa: E731
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        assert s.wait_for(lambda: st().get("loaded"), secs=8), "AI part missing"
        s.shot(f"{browser}-bob")
        print(browser, "bob state:", st())
        return st().get("canToggle") is False


if __name__ == "__main__":
    p = argparse.ArgumentParser()
    p.add_argument("--testn", type=int, required=True)
    p.add_argument("--remote", action="store_true")
    a = p.parse_args()
    if not a.remote:
        shots = str(Path.home() / ".cache/starbase-shots/ot5-bob")
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-ai-bob", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, a.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
