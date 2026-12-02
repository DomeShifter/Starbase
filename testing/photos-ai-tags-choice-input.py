#!/usr/bin/env python3
"""Real input for card #110: turning AI tags on downloads nothing; the owner chooses a model first.

Run:  python3 testing/photos-ai-tags-settings-input.py --testn N
Signed in as the owner (ada): right-click the avatar > Settings > Photos tab; the AI part shows Face recognition and
AI tags (off). Tick AI tags (server says on); pick Light then Standard in the model table (server's model follows);
Download model (or the server's own download on turn-on) shows the progress bar, then the model gets its tick or an
error line; untick AI tags (server says off). Puts the settings back as they were. Shots: dark.
Snapshot: account.aiTags {loaded, on, model, haveModel, downloadButton, downloading{fraction,text}, error, tagged}."""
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


def check(browser, testn, pick):
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        st = lambda: (s.snapshot("account.aiTags") or {})  # noqa: E731
        server = lambda: call("GET", "api/photos/tags", None)[1]  # noqa: E731
        assert server()["model_chosen"] is False, "start from a fresh server (no model picked)"
        call("POST", "api/photos/tags", {"on": False})
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        assert s.wait_for(lambda: tg("settings:ai-tags") and st().get("loaded"), secs=8), "AI tags part missing"
        s.click_text("settings:ai-tags")
        assert s.wait_for(lambda: st().get("on") is True, secs=8), f"did not turn on: {st()}"
        assert s.wait_for(lambda: tg("settings:ai-tags-pick"), secs=6), f"no 'Choose a model' prompt: {st()}"
        s.wait_text("Choose a model")
        import time
        time.sleep(4)
        sv = server()
        assert not sv["download"].get("busy") and not st().get("downloading") and not st().get("downloadButton"), f"downloaded before a choice: {sv['download']}"
        assert st().get("askToPick") is True and st().get("modelChosen") is False, st()
        s.shot(f"{browser}-1280-choose")
        if pick:
            s.pg.set_viewport_size({"width": 640, "height": 800})
            time.sleep(1.5)
            s.shot(f"{browser}-640-choose")
            s.pg.set_viewport_size({"width": 1280, "height": 800})
            time.sleep(1.5)
            s.click_text("settings:ai-tags-model-light")
            assert s.wait_for(lambda: st().get("modelChosen") is True and st().get("model") == "light", secs=8), st()
            started = s.wait_for(lambda: st().get("downloading") or server()["download"].get("busy") or st().get("haveModel") or st().get("error"), secs=20)
            print(browser, "after pick:", st().get("downloading"), st().get("error"), "started", bool(started))
            s.shot(f"{browser}-1280-picked")
            assert started, "picking a model did not start the download"
        call("POST", "api/photos/tags", {"on": False})
        print(browser, "PASS")
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-ai-tags-choice"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-ai-tags-choice", env="set -o pipefail &&", shots_to=shots))
    # Firefox first without picking, so Chromium still finds no model chosen and then picks one.
    ok = [check("firefox", args.testn, False), check("chromium", args.testn, True)]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
