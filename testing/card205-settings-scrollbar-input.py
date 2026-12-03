#!/usr/bin/env python3
"""Real-input check of card 205 (Settings: one clear scroll bar), Chromium + Firefox, light + dark.
 1. Window 1280x520 (so the tabs overflow). Drive: right-click the avatar -> Settings; dark: Appearance > Dark.
 2. Tabs Photos, Folders, Appearance: target settings:scroll exists (the tab's ONE scroll area).
 3. account.settingsDialog.scrollHandle is [128,134,139] light / [107,112,121] dark (3:1+ on the card).
 4. Photos tab: wheel over settings:scroll moves its content (a target inside, e.g.
    settings:ai-tags-model-standard, changes y); drag the bar's handle (right 6 px of settings:scroll) down: moves again.
 5. Crop of the bar (right 16 px of settings:scroll) is saved at 2x: LOOK: one continuous track, visible handle,
    no second bar beside or below it.
    card205-settings-scrollbar-input.py --testn 47
"""
import os, sys, time

sys.path.insert(0, os.environ.get("STARBASE_UI_DIR", os.path.expanduser("~/.claude/tools")))
from starbase_ui import Session, ship_and_run  # noqa: E402

BROWSERS = ["chromium", "firefox"]
WANT = {"light": [128, 134, 139], "dark": [107, 112, 121]}


def run(base, testn):
    fails = 0
    for br in BROWSERS:
        for theme in ("light", "dark"):
            try:
                with Session(br, testn=testn, base=base, outdir="shots", theme=theme) as s:
                    res = {}
                    snap = lambda k: s.snapshot(k)
                    tg = lambda: snap("targets") or {}
                    s.pg.set_viewport_size({"width": 1280, "height": 520})
                    s.sign_in("ada"); s.open("drive"); time.sleep(2)
                    s.click_text("account:avatar", button=3)
                    res["open"] = bool(s.wait_for(lambda: (snap("account.settingsDialog") or {}).get("width"), 10))
                    if theme == "dark":
                        s.click_text("appearance:now"); time.sleep(1)
                    res["handle-colour"] = (snap("account.settingsDialog") or {}).get("scrollHandle") == WANT[theme]
                    for tab in ("Folders", "Appearance", "Photos"):
                        s.click_text(f"tab:{tab}"); time.sleep(1.5)
                        res[f"one-scroll-{tab}"] = "settings:scroll" in tg()
                    x, y, w, h = tg()["settings:scroll"][:4] if len(tg()["settings:scroll"]) == 4 else (0, 0, 0, 0)
                    mark = "settings:ai-tags-model-standard"
                    y0 = (tg().get(mark) or [0, 0])[1]
                    s.pg.mouse.move(x + w / 2, y + h / 2); s.pg.mouse.wheel(0, 300); time.sleep(0.8)
                    y1 = (tg().get(mark) or [0, 0])[1]
                    res["wheel"] = y1 != y0
                    s.pg.mouse.wheel(0, -900); time.sleep(0.6)
                    s.pg.screenshot(path=f"shots/card205-{br}-{theme}-bar.png", clip={"x": x + w - 16, "y": y, "width": 16, "height": h}, scale="device")
                    s.pg.mouse.move(x + w - 4, y + 12); s.pg.mouse.down(); s.pg.mouse.move(x + w - 4, y + h / 2, steps=8); s.pg.mouse.up(); time.sleep(0.8)
                    res["drag"] = (tg().get(mark) or [0, 0])[1] != y0
                    s.shot(f"card205-{br}-{theme}-photos")
                    # smoke: close Settings, wheel the Drive list
                    s.key("Escape"); time.sleep(1)
                    res["closed"] = "tab:Photos" not in tg()
                    print(f"{'PASS' if all(res.values()) else 'FAIL'} [{br} {theme}] {res}", flush=True)
                    fails += not all(res.values())
            except Exception as e:
                fails += 1; print(f"FAIL [{br} {theme}] {type(e).__name__}: {str(e)[:200]}", flush=True)
    return fails


if __name__ == "__main__":
    a = sys.argv[1:]
    arg = lambda k, d=None: a[a.index(k) + 1] if k in a else d
    testn = int(arg("--testn", 0)) or None
    base = arg("--base")
    if arg("--browsers"): BROWSERS[:] = arg("--browsers").split(",")
    if "--remote" not in a:
        out = os.environ.get("SHOTS", os.path.expanduser("~/.cache/starbase-shots/b205"))
        sys.exit(ship_and_run(os.path.abspath(__file__), a, "/tmp/card205", pyname="card205_settings_scrollbar_input.py", shots_to=out))
    sys.exit(1 if run(base, testn) else 0)
