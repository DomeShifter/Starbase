#!/usr/bin/env python3
# Last updated: 2026-11-30T00:00:00Z
"""Real-input check of the Sheets chart, named-ranges and protected-ranges panels, find and the sheet-tab menu
(card #85, PR 2). Per browser, light theme, 1600 x 900. Not run by the builder.
 1. named ranges: Alt+/ "Named ranges" opens the panel (names:panel, names:close, names:grip); "+ Add a range"
    (names:add), Done adds a name (snapshot namedRanges grows by 1); close x (names:close) shuts it.
 2. protected ranges: "Protected sheets and ranges" -> protect:panel; protect:add, Done; close x.
 3. chart: Alt+/ "Chart" inserts a chart and opens chart:panel; chart:tab_customise then chart:tab_setup; chart:close.
 4. find: Ctrl+F shows the bar (findbar:prev/next/more/close); findbar:more opens the dialog (find:find, find:done).
 5. sheet tab: tab:<name> and tab:menu:<name> targets; the menu rows 'Duplicate' and 'Delete' are targets.
Run: sheets_panels_rest_input.py --testn N"""
import argparse, os, sys, time
from pathlib import Path
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402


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
    snap = lambda: s.snapshot() or {}
    tg = lambda: snap().get("targets") or {}
    type_ = lambda t: [s.key("space" if c == " " else c, settle=0.15) for c in t]
    s.click_xy(640, 300)
    for v in "12345":
        type_(v); s.key("Return", settle=0.3)
    s.click_xy(640, 300); [s.key("shift+Down") for _ in range(4)]
    cmd = lambda name: (s.key("alt+slash"), type_(name), s.key("Return"), time.sleep(2))
    # 1 named ranges
    n0 = len(snap().get("namedRanges") or [])
    cmd("Named ranges")
    rec("names: panel opens in the shared frame", poll(lambda: all(k in tg() for k in ("names:panel", "names:close", "names:grip"))))
    if "names:add" in tg(): s.click_text("names:add"); time.sleep(1)
    rec("names: name box is a house text box", "names:name" in tg())
    s.shot(f"{br}-names-1"); s.click_text("Done"); time.sleep(1.5)
    rec(f"names: Done adds a name ({n0} -> {len(snap().get('namedRanges') or [])})", len(snap().get("namedRanges") or []) == n0 + 1)
    s.click_text("names:close"); rec("names: close x shuts the panel", poll(lambda: "names:panel" not in tg(), 5))
    # 2 protected ranges
    cmd("Protected sheets and ranges")
    rec("protect: panel opens in the shared frame", poll(lambda: all(k in tg() for k in ("protect:panel", "protect:close", "protect:grip"))))
    if "protect:add" in tg(): s.click_text("protect:add"); time.sleep(1)
    rec("protect: description box is a house text box", "protect:desc" in tg())
    s.shot(f"{br}-protect-1"); s.click_text("Cancel"); time.sleep(1)
    s.click_text("protect:close"); rec("protect: close x shuts the panel", poll(lambda: "protect:panel" not in tg(), 5))
    # 3 chart
    c0 = (snap().get("ruleCounts") or {}).get("charts", 0)
    cmd("Chart")
    rec("chart: panel opens in the shared frame", poll(lambda: all(k in tg() for k in ("chart:panel", "chart:close", "chart:grip"))))
    rec(f"chart: a chart was added ({c0} -> {(snap().get('ruleCounts') or {}).get('charts')})", (snap().get("ruleCounts") or {}).get("charts") == c0 + 1)
    rec("chart: data range box is a house text box", "chart:range" in tg())
    s.click_text("chart:tab_customise"); time.sleep(1); s.shot(f"{br}-chart-customise")
    s.click_text("chart:tab_setup"); time.sleep(1)
    s.click_text("chart:close"); rec("chart: close x shuts the panel", poll(lambda: "chart:panel" not in tg(), 5))
    # 4 find
    s.key("ctrl+f"); rec("find: bar shows its buttons", poll(lambda: all(k in tg() for k in ("findbar:text", "findbar:prev", "findbar:next", "findbar:more", "findbar:close"))))
    s.click_text("findbar:more"); rec("find: dialog opens", poll(lambda: "find:find" in tg() and "find:done" in tg()))
    s.shot(f"{br}-find-dialog"); s.click_text("find:done"); rec("find: Done closes the dialog", poll(lambda: "find:find" not in tg(), 5))
    # 5 sheet tab menu
    tabs = [k for k in tg() if k.startswith("tab:menu:")]
    rec("tabs: tab and menu-arrow targets exist", bool(tabs) and tabs[0].replace("tab:menu:", "tab:") in tg())
    if tabs:
        s.click_text(tabs[0]); time.sleep(1)
        rec("tabs: menu rows are targets (Duplicate, Rename)", poll(lambda: "Duplicate" in tg() and "Rename" in tg(), 5))
        s.shot(f"{br}-tab-menu"); s.key("Escape")


def check(br, testn):
    res = []
    try:
        with Session(br, testn=testn, theme="light") as s:
            s.sign_in(); run(s, br, res)
    except Exception as e:
        import traceback; res.append(False); print(f"FAIL {br}: exception {e!r}", traceback.format_exc()[-400:], flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(); ap.add_argument("--testn", type=int, default=35)
    ap.add_argument("--browser", choices=("chromium", "firefox")); ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/sheetsrest", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/sp85b")))
    sys.exit(0 if all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))]) else 1)
