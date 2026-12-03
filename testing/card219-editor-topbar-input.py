#!/usr/bin/env python3
# Last updated: 2026-12-03T11:18:33Z
"""Card 219: the Docs, Slides and Sheets editors' top bar lines up with Drive's (real input).
Run:  testing/card219-editor-topbar-input.py http://<host>:<port> [--browser chromium|firefox] [--user NAME]
      (or through the kit: starbase-browser-kit run card219 testing/card219-editor-topbar-input.py)
For light and dark, at 1440 and 900 px wide: opens Drive, reads the logo and account picture boxes from the test
hook's `bar_boxes`, then opens each editor (the same way testing/topbar-align.py does: no seeding needed) and
  1. compares its logo and account picture with Drive's (must match within 1 px: before card 219 the logo sat
     4 px left and 2 px lower, the picture 2 px lower);
  2. clicks the logo: the app switcher must open (target `bar:apps-panel`), Escape closes it;
  3. clicks the account picture: something new must appear (the account menu), Escape closes it;
  4. clicks the middle of the page, types, and wheel-scrolls it: printed as NOTE lines (what changed in the hook).
Screenshots: shots/<browser>-<theme>-<width>-<app>.png (copied to ~/.cache/starbase-shots/b219 when run locally).
Exit 0 = pass, 1 = a failure (listed)."""
import json, os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

WIDTHS = (1440, 900)
HEIGHT = 900
EDITORS = ("sheets", "docs", "slides")
PARTS = ("logo", "avatar")
TOL = 1.0


def snap(S):
    return S.snapshot() or {}


def boxes(S):
    return snap(S).get("bar_boxes") or {}


def targets(S):
    return snap(S).get("targets") or {}


def open_app(S, app):
    S.open(app)
    S.wait_for(lambda: all(p in boxes(S) for p in PARTS), secs=20)
    time.sleep(1)  # fonts and the account picture settle
    return boxes(S)


def diff(a, b):
    d = [abs(p - q) for p, q in zip(a, b)]
    i = max(range(4), key=lambda k: d[k])
    return d[i], "xywh"[i]


def clicks(S, app, tag):
    """Real clicks on the logo and the account picture, then the page itself. Returns failures."""
    bad = []
    S.click_text("bar:logo")
    opened = S.wait_for(lambda: "bar:apps-panel" in targets(S), secs=5)
    print(f"{tag}: logo click -> app switcher {'open' if opened else 'NOT open'}", flush=True)
    if not opened:
        bad.append(f"{tag}: clicking the logo did not open the app switcher")
    S.pg.keyboard.press("Escape"); time.sleep(0.6)
    if "bar:apps-panel" in targets(S):
        S.click_text("bar:logo"); time.sleep(0.6)  # the switcher toggles on the logo too
    before = set(targets(S))
    S.click_text("bar:account")
    grew = S.wait_for(lambda: len(set(targets(S)) - before) > 0, secs=5)
    new = sorted(set(targets(S)) - before)
    print(f"{tag}: account picture click -> new targets {new[:6]}", flush=True)
    if not grew:
        bad.append(f"{tag}: clicking the account picture opened nothing")
    S.pg.keyboard.press("Escape"); time.sleep(0.6)
    # The main content still takes clicks, typing and the wheel (notes only: each editor reports it differently).
    w = S.pg.viewport_size["width"]
    s0 = json.dumps(snap(S), sort_keys=True)
    S.pg.mouse.click(w // 2, 450); S.pg.keyboard.type("ab", delay=40); time.sleep(1)
    s1 = json.dumps(snap(S), sort_keys=True)
    S.pg.mouse.move(w // 2, 500); S.pg.mouse.wheel(0, 400); time.sleep(0.8)
    s2 = json.dumps(snap(S), sort_keys=True)
    print(f"NOTE {tag}: click+type changed the hook: {s0 != s1}; wheel changed it: {s1 != s2}", flush=True)
    return bad


def launcher():
    shots = os.path.expanduser("~/.cache/starbase-shots/b219")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/card219", pyname="p.py", shots_to=shots))


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    rows, bad = [], []
    for theme in ("light", "dark"):
        S = ui.Session(br, base=base, theme=theme)
        try:
            S.sign_in(user)
            for w in WIDTHS:
                S.pg.set_viewport_size({"width": w, "height": HEIGHT})
                ref = open_app(S, "drive")
                S.pg.screenshot(path=f"shots/{br}-{theme}-{w}-drive.png")
                for app in EDITORS:
                    tag = f"{app} {w} {theme}"
                    try:
                        got = open_app(S, app)
                        S.pg.screenshot(path=f"shots/{br}-{theme}-{w}-{app}.png")
                    except Exception as e:
                        bad.append(f"{tag}: did not open ({e})"); continue
                    for part in PARTS:
                        r, g = ref.get(part), got.get(part)
                        if r is None or g is None:
                            rows.append((tag, part, "missing", "FAIL", g)); bad.append(f"{tag}: {part} box missing")
                            continue
                        d, what = diff(r, g)
                        ok = d <= TOL
                        rows.append((tag, part, f"{d:.1f} ({what})", "ok" if ok else "FAIL", g))
                        if not ok:
                            bad.append(f"{tag}: {part} is {d:.1f} px off Drive ({what}): drive {r} vs {g}")
                    if w == WIDTHS[0]:
                        bad += clicks(S, app, tag)
        finally:
            S.close()
    print(f"{'editor width theme':22} {'part':6} {'off Drive':10} result  box [x,y,w,h]")
    for tag, part, d, res, g in rows:
        print(f"{tag:22} {part:6} {d:10} {res:6}  {g}")
    if bad:
        for m in bad:
            print("FAIL " + m)
        sys.exit(1)
    print(f"PASS: the editors' logo and account picture line up with Drive ({len(rows)} checks), logo and picture clicks work")


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: launcher()
