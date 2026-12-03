#!/usr/bin/env python3
"""Real input for card #203: switching AI tags on (model already picked) starts the model download at once.

Run:  python3 testing/card203-photos-ai-tags-download-input.py --testn N   (a server WITHOUT the picture model)
Signed in as the owner (ada): the model is picked first through the API while AI tags are off (card 110: no download
before a choice), then right-click the avatar > Settings > Photos tab > tick AI tags. Expect: within a few seconds the
download progress bar shows (snapshot account.aiTags.downloading, or the server's download.busy), WITHOUT pressing
"Download model". Untick AI tags at the end. Card 204 (best copy says why) is checked by
testing/card199-photos-lookalikes-input.py (actions: "best copy says why"). Shots: dark."""
import argparse
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

FETCH = """async ([method, path, body]) => {
  const r = await fetch(path, {method, headers: {'Content-Type': 'application/json'},
                               body: body === null ? undefined : JSON.stringify(body)});
  return [r.status, await r.json().catch(() => null)];
}"""


def check(browser, testn, first):
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        st = lambda: (s.snapshot("account.aiTags") or {})  # noqa: E731
        server = lambda: call("GET", "api/photos/tags", None)[1]  # noqa: E731
        call("POST", "api/photos/tags", {"on": False})
        call("POST", "api/photos/tags", {"model": "light"})
        sv = server()
        assert sv["missing"], f"needs a server without the picture model: {sv.get('missing')}"
        assert not first or not sv["download"].get("busy"), f"a download is already running: {sv['download']}"
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        assert s.wait_for(lambda: tg("settings:ai-tags") and st().get("loaded"), secs=8), "AI tags part missing"
        s.click_text("settings:ai-tags")
        assert s.wait_for(lambda: st().get("on") is True, secs=8), f"did not turn on: {st()}"
        started = s.wait_for(lambda: st().get("downloading") or st().get("haveModel") or st().get("error"), secs=10)
        print(browser, "after switch on:", st().get("downloading"), st().get("error"), flush=True)
        s.shot(f"{browser}-1280-switched-on")
        assert started, f"switching AI tags on did not start the download: {server()['download']}"
        call("POST", "api/photos/tags", {"on": False})
        print(browser, "PASS")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card203"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card203", env="set -o pipefail &&", shots_to=shots))
    # Chromium starts the download; Firefox then sees it running (or the model already here).
    ok = [check("chromium", args.testn, True), check("firefox", args.testn, False)]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
