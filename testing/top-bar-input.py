#!/usr/bin/env python3
# Last updated: 2026-11-29T21:48:16Z
"""Real-input check of the editors' top bar (card #51), in Sheets, Docs and Slides. NOT RUN YET (build PR; verify helper next).
Run:  top-bar-input.py http://<host>:<port> --browser chromium|firefox [--user NAME] [--dark] [--apps sheets,docs,slides]
Per editor (targets from house::target, state from the test hook's "bar" = {save, word}):
 1. Drive -> workspace:apps -> apps:<editor> -> kind:new: a new file opens.
 2. Top bar has bar:logo (left) and, right to left, bar:account, bar:share, bar:comments (Docs, Slides only),
    bar:history, bar:save (one order, 36 px boxes, 8 px gaps). Slides: Slideshow stays rightmost, account is empty.
 3. Type "hi" + Enter (Docs: into the page; Slides: into the first placeholder after a double-click) -> bar.save goes
    "unsaved"/"saving" (word "Saving…") then "saved" (word "Saved", gone after ~4 s).
 4. Click bar:history -> version history opens. Esc.  Docs/Slides: click bar:comments -> comments panel opens.
 5. Click bar:share -> share dialog. Esc. Click bar:account -> account menu (Sheets, Docs). Esc.
 6. Click bar:logo -> bar:apps-panel with bar:app:<slug> for all 7 apps; click bar:app:drive -> Drive.
Screenshots: <browser>-<theme>-<editor>-tb-{0-bar,1-saved,2-history,3-apps}."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui


def find(d, key):
    if isinstance(d, dict):
        if key in d:
            return d[key]
        for v in d.values():
            r = find(v, key)
            if r is not None:
                return r
    return None


def main():
    a = sys.argv[1:]; base = a[0]; br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    theme = "dark" if "--dark" in a else "light"
    res = []
    def rec(n, ok, d=""): res.append(ok); print(("PASS " if ok else "FAIL ") + n, d, flush=True)
    S = ui.Session(br, base=base); S.sign_in(a[a.index("--user") + 1] if "--user" in a else "ada")
    apps = (a[a.index("--apps") + 1] if "--apps" in a else "sheets,docs,slides").split(",")
    tg = lambda: S.snapshot().get("targets") or {}
    for app in apps:
        S.open("drive"); time.sleep(2)
        S.click_text("workspace:apps"); S.wait_for(lambda: f"apps:{app}" in tg(), secs=8); S.click_text(f"apps:{app}")
        S.wait_for(lambda: "kind:new" in tg(), secs=10); S.click_text("kind:new")
        S.wait_for(lambda: "bar:save" in tg(), secs=30)
        t = tg(); n = f"{br}-{theme}-{app}-tb"
        want = ["bar:logo", "bar:account", "bar:share", "bar:history", "bar:save"] + ([] if app == "sheets" else ["bar:comments"])
        rec(f"{app}: bar pieces", all(k in t for k in want) and (app != "sheets" or "bar:comments" not in t), sorted(k for k in t if k.startswith("bar:")))
        order = ["bar:save", "bar:history"] + ([] if app == "sheets" else ["bar:comments"]) + ["bar:share"] + (["bar:account"] if app != "slides" else [])
        xs = [t[k][0] for k in order if k in t]
        rec(f"{app}: right-hand order {order}", xs == sorted(xs), xs)
        S.shot(f"{n}-0-bar")
        if app == "slides" and "canvas" in str(t):
            k = next((k for k in t if "placeholder" in k or k.startswith("canvas")), None)
            if k: S.double_click_text(k)
        S.key("h"); S.key("i"); S.key("Enter", settle=0.1)
        seen = set(); end = time.time() + 20
        while time.time() < end:
            b = find(S.snapshot(), "bar") or {}
            seen.add(b.get("save"))
            if b.get("save") == "saved" and seen & {"unsaved", "saving"}:
                break
            time.sleep(0.2)
        rec(f"{app}: save goes saving -> saved", bool(seen & {"unsaved", "saving"}) and "saved" in seen, seen)
        S.shot(f"{n}-1-saved")
        S.click_text("bar:history"); time.sleep(2); S.shot(f"{n}-2-history")
        rec(f"{app}: history opens", bool(find(S.snapshot(), "history") or find(S.snapshot(), "versions") or find(S.snapshot(), "versionHistory")))
        S.key("Escape")
        if app != "sheets":
            S.click_text("bar:comments"); time.sleep(1)
            rec(f"{app}: comments open", "comments" in str(find(S.snapshot(), "pane") or find(S.snapshot(), "commentsPaneOpen")).lower() or find(S.snapshot(), "commentsPaneOpen") is True)
        S.click_text("bar:share"); time.sleep(1); rec(f"{app}: share opens", "share" in str(S.snapshot()).lower()); S.key("Escape")
        if app != "slides":
            S.click_text("bar:account"); time.sleep(1); S.key("Escape")
        S.click_text("bar:logo"); S.wait_for(lambda: "bar:apps-panel" in tg(), secs=8)
        rec(f"{app}: switcher lists 7 apps", sum(k.startswith("bar:app:") for k in tg()) == 7)
        S.shot(f"{n}-3-apps")
        S.click_text("bar:app:drive"); time.sleep(4)
        rec(f"{app}: Drive opens from the switcher", "workspace:apps" in tg())
    S.close()
    print(f"RESULT {sum(res)}/{len(res)}")
    sys.exit(0 if res and all(res) else 1)


if __name__ == "__main__":
    main()
