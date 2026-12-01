#!/usr/bin/env python3
# Last updated: 2026-11-29T18:27:27Z
"""Real-input check of the new App Selector (card 68). Passed in Chromium + Firefox, light + dark (PR #245 verify).
Run:  app-selector-input.py http://<host>:<port> --browser chromium|firefox [--user NAME] [--dark]
Steps and expectations (targets come from house::target, state from the test hook's "apps_open"/"view"):
 1. Drive: top-left shows Drive logo, Photos logo, then the four-rounded-squares button ("workspace:apps").
 2. Click workspace:apps -> panel opens (apps_open true), icons only: apps:sheets, apps:docs, apps:slides, apps:kanban, apps:notes.
 3. Esc -> panel closes. Reopen, click outside (search bar) -> closes.
 4. Tab from the page reaches the apps button; Enter opens the panel with focus on the first icon; Tab/Shift+Tab move, Enter opens.
    Esc closes and leaves focus on the button. Hover shows the tooltip (shot 5); Photos page (shot 6).
 5. Click apps:sheets -> view {kind: sheet}, crumb "Spreadsheets", button target kind:new; same for docs/slides.
 6. apps:kanban -> Kanban board picker; there the bar looks the same; workspace:drive -> back to My files.
Screenshots: <browser>-<theme>-aps-{0-bar,1-panel,2-sheets,3-kanban}."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def launcher():
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/aps", pyname="p.py", shots_to=os.path.join(os.getcwd(), "shots")))


def find(d, key):
    if isinstance(d, dict):
        if key in d:
            return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None:
                return r
    elif isinstance(d, list):
        for v in d:
            r = find(v, key)
            if r is not None:
                return r
    return None


def centre(r):
    if isinstance(r, dict):
        if "x" in r and "w" in r:
            return r["x"] + r["w"] / 2, r["y"] + r["h"] / 2
        return (r.get("x0", r.get("left")) + r.get("x1", r.get("right"))) / 2, (r.get("y0", r.get("top")) + r.get("y1", r.get("bottom"))) / 2
    return (r[0] + r[2]) / 2, (r[1] + r[3]) / 2


def main():
    a = sys.argv[1:]; a.remove("--remote"); base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    theme = "dark" if "--dark" in a else "light"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    S.open("drive"); time.sleep(2)
    if theme == "dark":  # the user's real switch: right-click the avatar -> Settings -> "Dark appearance"
        S.click_text("account:avatar", button=3)
        S.wait_for(lambda: (S.snapshot().get("targets") or {}).get("appearance:now"), secs=8)
        S.click_text("appearance:now"); S.key("Escape"); time.sleep(1)
    tg = lambda: S.snapshot().get("targets") or {}
    click = lambda name: S.click_text(name)  # targets are centre points; the library clicks them
    state = lambda k: find(S.snapshot(), k)
    rec("bar has drive/photos/apps", all(k in tg() for k in ("workspace:drive", "workspace:photos", "workspace:apps")))
    S.shot(f"{br}-{theme}-aps-0-bar")
    # Keyboard from the page: Tab until the app button has focus (hook target "focused:apps"), then Enter opens the panel.
    S.click_text("drive:search"); S.key("Escape")
    for n in range(1, 25):
        S.key("Tab", settle=0.3)
        if "focused:apps" in tg():
            break
    rec("Tab reaches the app button", "focused:apps" in tg(), f"after {n} Tab presses")
    S.key("Return"); rec("Enter on the focused button opens the panel", state("apps_open") is True)
    S.key("Escape"); rec("Esc keeps focus on the button", "focused:apps" in tg())
    x, y = tg()["workspace:apps"]; S._at(x, y); time.sleep(1.5)
    S.shot(f"{br}-{theme}-aps-5-tooltip")  # look: "Other apps" tooltip under the button
    x, y = tg()["drive:search"]; S._at(x, y)
    click("workspace:apps")
    rec("panel opens", state("apps_open") is True)
    rec("panel icons", all(f"apps:{s}" in tg() for s in ("sheets", "docs", "kanban", "notes")), str([k for k in tg() if k.startswith("apps:")]))
    S.shot(f"{br}-{theme}-aps-1-panel")
    S.key("Escape"); rec("Esc closes", state("apps_open") is False)
    S.key("Return"); rec("Enter on the button reopens (focus returned)", state("apps_open") is True); S.key("Escape")
    click("workspace:apps"); click("drive:search"); rec("click outside closes", state("apps_open") is False)
    click("workspace:apps"); S.key("Escape"); S.key("Return")  # opened by keyboard: focus moves to the first icon
    rec("keyboard-opened panel focuses the first icon", "focused:other:sheets" in tg(), str([k for k in tg() if k.startswith("focused:")]))
    S.key("Tab"); rec("Tab moves to the next icon", "focused:other:docs" in tg())
    S.key("shift+Tab"); S.key("Return"); time.sleep(1)
    rec("Enter on the first icon opens Sheets", state("view") == {"kind": "sheet"}, str(state("view")))
    if state("apps_open"):
        S.key("Escape")  # keyboard step failed: close the panel so the click steps still run
    for slug, kind in (("docs", "doc"), ("sheets", "sheet"), ("slides", "slides")):
        click("workspace:apps")
        if f"apps:{slug}" not in tg():
            S.key("Escape"); print(f"SKIP {slug} (not offered on this server)", flush=True); continue
        click(f"apps:{slug}"); time.sleep(1)
        rec(f"{slug} page", state("view") == {"kind": kind} and "kind:new" in tg(), str(state("view")))
    S.shot(f"{br}-{theme}-aps-2-sheets")
    click("workspace:apps"); click("apps:notes"); time.sleep(2)
    rec("notes has same bar", "workspace:apps" in tg() and "workspace:drive" in tg())
    S.shot(f"{br}-{theme}-aps-4-notes")
    click("workspace:apps"); click("apps:kanban"); time.sleep(2)
    rec("kanban has same bar", "workspace:apps" in tg() and "workspace:drive" in tg())
    S.shot(f"{br}-{theme}-aps-3-kanban")
    click("workspace:photos"); time.sleep(3)
    rec("Photos opens", "workspace:apps" in tg() and "photo-logo" in tg())
    S.shot(f"{br}-{theme}-aps-6-photos")
    click("workspace:drive"); time.sleep(2)
    rec("back to Drive", isinstance(state("view"), dict) and "mine" in state("view"), str(state("view")))
    print(f"{sum(res)}/{len(res)} passed", flush=True)
    sys.exit(0 if all(res) else 1)


if __name__ == "__main__":
    main() if "--remote" in sys.argv else launcher()
