#!/usr/bin/env python3
"""Real input for card #31 step 5: Settings > Photos > AI > AI tags (Chromium + Firefox, dark).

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


def check(browser, testn):
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        st = lambda: (s.snapshot("account.aiTags") or {})  # noqa: E731
        server = lambda: call("GET", "api/photos/tags", None)[1]  # noqa: E731
        before = server()
        if before["on"]:
            call("POST", "api/photos/tags", {"on": False})
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        assert s.wait_for(lambda: tg("settings:ai-tags") and st().get("loaded"), secs=8), "AI tags part missing"
        assert st().get("on") is False, st()
        s.shot(f"{browser}-ai-off")
        s.click_text("settings:ai-tags")
        assert s.wait_for(lambda: st().get("on") is True, secs=8), f"did not turn on: {st()}"
        assert server()["on"] is True
        for key in ("light", "standard"):
            assert s.wait_for(lambda: tg(f"settings:ai-tags-model-{key}") and not st().get("downloading"), secs=600), "download never ended"
            s.click_text(f"settings:ai-tags-model-{key}")
            assert s.wait_for(lambda: st().get("model") == key, secs=8), f"model {key} not picked: {st()}"
            assert server()["model"] == key
        saw_progress = bool(st().get("downloading"))
        if st().get("downloadButton"):
            s.click_text("settings:ai-tags-download")
        saw_progress |= bool(s.wait_for(lambda: st().get("downloading"), secs=10))
        if saw_progress:
            s.shot(f"{browser}-ai-downloading")
            print(browser, "progress:", st().get("downloading"))
        s.wait_for(lambda: not st().get("downloading"), secs=900)
        print(browser, "after download: haveModel", st().get("haveModel"), "error", st().get("error"), "progress seen", saw_progress)
        s.shot(f"{browser}-ai-on")
        s.click_text("settings:ai-tags")
        assert s.wait_for(lambda: st().get("on") is False, secs=8), f"did not turn off: {st()}"
        assert server()["on"] is False
        call("POST", "api/photos/tags", {"on": before["on"], "model": before["model"]})
        ok = saw_progress or st().get("haveModel")
        print(browser, "PASS" if ok else "FAIL (no progress and no model)")
        return bool(ok)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "photos-ai-tags-settings"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-ai-tags-settings", env="set -o pipefail &&", shots_to=shots))
    ok = [check(b, args.testn) for b in ("chromium", "firefox")]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
