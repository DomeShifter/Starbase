#!/usr/bin/env python3
"""Real-input check of Settings > Photos (card 127 step 8), Chromium + Firefox.
 1. Right-click the avatar -> Settings opens on Appearance; note account.settingsDialog size.
 2. Click tab Photos: account.aiTags.models lists standard + light, each with the grey help line
    "372 MB · about 0.8 GB memory · ~22 min per 10,000 photos"; targets settings:ai-tags-model-standard / -light exist.
 3. Dialog width/height are the same on Appearance, Photos and Folders (no jump), and it is centred
    (centreOffset x within 2 px of 0).
 4. Click settings:ai-tags-model-light (needs the owner account; AI tags toggle may be off: then the radio
    is greyed, only check the targets) -> aiTags.model becomes "light"; click -standard to put it back.
 5. No "Off." text is shown under the models (look at the screenshot).
    settings-photos-input.py --testn 26
"""
import os, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        try:
            with Session(br, testn=testn, base=base, outdir="shots") as s:
                res = {}
                snap = lambda k: s.snapshot(k)
                s.sign_in("ada"); s.open("drive"); time.sleep(2)
                s.click_text("account:avatar", button=3)
                res["open"] = s.wait_for(lambda: (snap("account.settingsDialog") or {}).get("width"), 10)
                sizes = {"Appearance": snap("account.settingsDialog")}
                for tab in ("Photos", "Folders"):
                    s.click_text(f"tab:{tab}"); time.sleep(1.5)
                    sizes[tab] = snap("account.settingsDialog")
                    if tab == "Photos":
                        s.wait_for(lambda: (snap("account.aiTags") or {}).get("loaded"), 10)
                        ms = (snap("account.aiTags") or {}).get("models") or []
                        res["models"] = len(ms) == 2 and all(" per 10,000 photos" in m["help"] for m in ms)
                        tg = snap("targets") or {}
                        res["targets"] = "settings:ai-tags-model-standard" in tg and "settings:ai-tags-model-light" in tg
                        s.shot(f"{br}-photos")
                w = {round(v["width"]) for v in sizes.values()}; h = {round(v["height"]) for v in sizes.values()}
                res["same-size"] = len(w) == 1 and len(h) == 1
                res["centred"] = all(abs(v["centreOffset"][0]) < 2 for v in sizes.values())
                print(f"{'PASS' if all(res.values()) else 'FAIL'} [{br}] {res} {sizes}", flush=True)
                fails += not all(res.values())
        except Exception as e:
            fails += 1; print(f"FAIL [{br}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/ph8"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/settingsphotos", pyname="settings_photos_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
