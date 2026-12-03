#!/usr/bin/env python3
"""Real input for card #203 (lead decision on PR #468): AI tags on with no model picked downloads nothing
(card 110) but says what to do next; picking a model then starts the download at once.

Run:  python3 testing/card203-photos-ai-tags-download-input.py --testn N   (a FRESH server WITHOUT the picture model,
no model picked yet). Signed in as the owner (ada): right-click the avatar > Settings > Photos tab > tick AI tags.
Firefox first: the "Choose a model / Pick the model ... below" hint shows above the model list (snapshot
account.aiTags.askToPick + target settings:ai-tags-pick, its left edge = the radio buttons' left edge), no download
starts, untick. Chromium: same hint, then click "Light" > download progress shows (account.aiTags.downloading)
WITHOUT pressing "Download model". Firefox again: switch on > progress (or the downloaded model) shows.
Card 204 is checked by testing/card199-photos-lookalikes-input.py. Shots: dark."""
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


def check(browser, testn, pick):
    """pick: None = hint only (then off), True = hint + pick Light, False = model already picked earlier."""
    with Session(browser, testn=testn, theme="dark") as s:
        s.sign_in("ada")
        s.open("drive")
        call = lambda *a: s.pg.evaluate(FETCH, list(a))  # noqa: E731
        tg = lambda n: (s.snapshot("targets") or {}).get(n)  # noqa: E731
        st = lambda: (s.snapshot("account.aiTags") or {})  # noqa: E731
        server = lambda: call("GET", "api/photos/tags", None)[1]  # noqa: E731
        call("POST", "api/photos/tags", {"on": False})
        sv = server()
        if pick is not False:
            assert sv.get("missing"), f"needs a server without the picture model: {sv.get('missing')}"
            assert sv.get("model_chosen") is False, f"needs a server with no model picked yet: {sv.get('model_chosen')}"
            assert not sv["download"].get("busy"), f"a download is already running: {sv['download']}"
        s.click_text("account:avatar", button=3)
        assert s.wait_for(lambda: tg("appearance:now"), secs=6), "Settings did not open"
        s.click_text("tab:Photos")
        assert s.wait_for(lambda: tg("settings:ai-tags") and st().get("loaded"), secs=8), "AI tags part missing"
        time.sleep(1.5)  # let the Photos tab settle (Firefox: the first click landed while it was still drawing)
        # The AI tags part sits below the fold of the Settings dialog: wheel-scroll it into view, as a user would.
        for _ in range(12):
            t = tg("settings:ai-tags")
            if t and t[1] < s.pg.viewport_size["height"] - 300:
                break
            s.pg.mouse.move(630, 400); s.pg.mouse.wheel(0, 300); time.sleep(0.6)
        print(browser, "ai-tags switch at", tg("settings:ai-tags"), flush=True)
        assert tg("settings:ai-tags")[1] < s.pg.viewport_size["height"] - 40, "could not scroll the AI tags switch into view"
        s.click_text("settings:ai-tags")
        if not s.wait_for(lambda: st().get("on") is True, secs=8):
            s.shot(f"{browser}-1280-switch-not-on")
            raise AssertionError(f"did not turn on: on={st().get('on')} canToggle={st().get('canToggle')}")
        if pick is False:
            ok = s.wait_for(lambda: st().get("downloading") or st().get("haveModel") or st().get("error"), secs=10)
            s.shot(f"{browser}-1280-picked-earlier")
            assert ok and not st().get("error"), f"no progress after switching on with a model picked: {st()}"
            print(browser, "PASS (model picked earlier: progress shows)", st().get("downloading"), flush=True)
            call("POST", "api/photos/tags", {"on": False})
            return True
        hint = s.wait_for(lambda: st().get("askToPick") and tg("settings:ai-tags-pick"), secs=6)
        s.shot(f"{browser}-1280-pick-hint")
        assert hint, f"no 'pick a model' hint after switching on with no model: {st()}"
        h, r = tg("settings:ai-tags-pick"), tg("settings:ai-tags-model-light")
        assert h and r, f"hint or Light radio target missing: {h} {r}"
        print(browser, "hint x/y", h[:2] if isinstance(h, list) else h, "light radio", r[:2] if isinstance(r, list) else r, flush=True)
        time.sleep(3)
        assert not server()["download"].get("busy"), "a download started before a model was picked (card 110)"
        if pick is None:
            call("POST", "api/photos/tags", {"on": False})
            print(browser, "PASS (hint shows, nothing downloads)", flush=True)
            return True
        s.click_text("settings:ai-tags-model-light")
        started = s.wait_for(lambda: st().get("downloading") or st().get("haveModel") or st().get("error"), secs=12)
        print(browser, "after picking Light:", st().get("downloading"), st().get("downloadButton"), st().get("error"), flush=True)
        s.shot(f"{browser}-1280-picked-light")
        assert started and not st().get("error"), f"picking Light did not start the download: {server()['download']}"
        p = s.wait_for(lambda: tg("settings:ai-tags-progress"), secs=4)
        assert p or st().get("haveModel"), "progress bar not drawn"
        if p:  # it starts below the fold: picking scrolls it into view
            assert 0 < p[1] < s.pg.viewport_size["height"] - 60, f"progress bar not in view: y={p[1]}"
        call("POST", "api/photos/tags", {"on": False})
        print(browser, "PASS (pick Light starts the download)", flush=True)
        return True


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--remote", action="store_true")
    parser.add_argument("--picked", action="store_true", help="only the 'model picked earlier' checks")
    args = parser.parse_args()
    if not args.remote:
        shots = str(Path.home() / ".cache/starbase-shots" / os.environ.get("SHOTS", "card203"))
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-card203", env="set -o pipefail &&", shots_to=shots))
    # Firefox: hint only; Chromium: hint + pick Light; Firefox: model picked earlier, progress shows.
    if args.picked:  # a rerun after the model was picked (and maybe downloaded) by an earlier run
        ok = [check("firefox", args.testn, False), check("chromium", args.testn, False)]
    else:
        ok = [check("firefox", args.testn, None), check("chromium", args.testn, True), check("firefox", args.testn, False)]
    print("PASS" if all(ok) else "FAIL")
    sys.exit(0 if all(ok) else 1)
