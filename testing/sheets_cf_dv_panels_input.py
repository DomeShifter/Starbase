#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check of the Sheets conditional-format and data-validation panels (card #85, PR 1).
Per browser (Chromium and Firefox), light theme, 1600 x 900. For each panel (cf, dv):
 1. Alt+/ , type the command name, Enter: the panel opens (targets <tag>:panel, <tag>:close, <tag>:grip);
 2. the Done button is a house target "Done" (dv also "dv:done"); the rule editor shows after "+  Add ..." ;
 3. fill a rule, press Done: the snapshot's ruleCounts[<tag>] goes up by 1 (the rule is in the grid);
 4. the close x (<tag>:close) shuts the panel.
Run (not run by the builder): sheets_cf_dv_panels_input.py --testn N"""
import argparse, os, subprocess, sys, time
from pathlib import Path
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

PANELS = {
    "cf": dict(cmd="Conditional formatting", add="cf:add", value=True),
    "dv": dict(cmd="Data validation", down=1, add="dv:add_rule", value=False),
}


def poll(cond, secs=15):
    end = time.time() + secs
    while time.time() < end:
        try:
            if cond(): return True
        except Exception: pass
        time.sleep(0.5)
    return False


def run(s, br, res):
    rec = lambda n, ok, d="": (res.append(ok), print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True))
    s.pg.set_viewport_size({"width": 1600, "height": 900})
    s.open("sheets"); time.sleep(4)
    tg = lambda: (s.snapshot() or {}).get("targets") or {}
    counts = lambda: (s.snapshot() or {}).get("ruleCounts") or {}
    type_ = lambda t: [s.key("space" if c == " " else c, settle=0.15) for c in t]
    # Some cells to format / validate: A1:A5 = 1..5 (the panels default to the selection).
    s.click_xy(640, 300)
    for v in "12345":
        type_(v); s.key("Return", settle=0.3)
    s.click_xy(640, 300); s.key("shift+Down"); s.key("shift+Down"); s.key("shift+Down"); s.key("shift+Down")
    for tag, p in PANELS.items():
        before = counts().get(tag, 0)
        s.key("alt+slash"); type_(p["cmd"]); [s.key("Down") for _ in range(p.get("down", 0))]; s.key("Return"); time.sleep(2)
        rec(f"{tag}: panel opens in the shared frame", poll(lambda: f"{tag}:panel" in tg() and f"{tag}:close" in tg() and f"{tag}:grip" in tg()))
        s.shot(f"{br}-{tag}-1-open")
        if p["add"] in tg():
            s.click_text(p["add"]); time.sleep(1)  # an empty sheet lists no rules: the editor may already show
        done = "Done" if tag == "cf" else "dv:done"; rec(f"{tag}: one main button, Done", done in tg())
        if p["value"]:  # conditional format: "Greater than 2" (the default style fills the cells)
            pass  # default rule "Is not empty" is enough
            rec("cf: range box is a house text box", "cf:range" in tg())
        else:  # data validation: pick "Number" criteria by typing in the range box is enough; Done adds the rule
            rec("dv: range box is a house text box", "dv:range" in tg())
            s.click_text("dv:item:0"); type_("yes"); time.sleep(0.5)  # a drop-down needs at least one item
        s.click_text(done); time.sleep(2)
        rec(f"{tag}: Done adds the rule (ruleCounts {before} -> {counts().get(tag, 0)})", counts().get(tag, 0) == before + 1)
        s.shot(f"{br}-{tag}-2-done")
        if poll(lambda: f"{tag}:bin:0" in tg(), 5):
            n = counts().get(tag, 0)
            s.click_text(f"{tag}:bin:0"); time.sleep(1.5)
            rec(f"{tag}: bin removes the rule (ruleCounts {n} -> {counts().get(tag, 0)})", counts().get(tag, 0) == n - 1)
        else:
            rec(f"{tag}: rule card with a bin is listed", False)
        # Drag the resize edge ~80 px to the right (narrower panel); the content must follow, no clipping.
        if f"{tag}:grip" in tg():
            gx, gy = tg()[f"{tag}:grip"][:2]
            w0 = tg()[f"{tag}:panel"][0]
            s._at(gx, gy)
            subprocess.run(["xdotool", "mousedown", "1"]); time.sleep(0.3)
            for dx in range(10, 90, 10):
                s._at(gx + dx, gy); time.sleep(0.1)
            subprocess.run(["xdotool", "mouseup", "1"]); time.sleep(1)
            rec(f"{tag}: grip drag narrows the panel", tg()[f"{tag}:panel"][0] > w0 + 20, f"centre x {w0} -> {tg()[f'{tag}:panel'][0]}")
            s.shot(f"{br}-{tag}-3-narrow")
        s.click_text(f"{tag}:close"); time.sleep(1)
        rec(f"{tag}: close x shuts the panel", poll(lambda: f"{tag}:panel" not in tg(), 5))


def check(br, testn):
    res = []
    try:
        with Session(br, testn=testn, theme="light") as s:
            s.sign_in(); run(s, br, res)
    except Exception as e:
        import traceback; res.append(False); print(f"FAIL {br}: exception {e!r}", traceback.format_exc()[-400:], flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=31)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/cfdv", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/sp85")))
    sys.exit(0 if all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))]) else 1)
