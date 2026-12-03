#!/usr/bin/env python3
# Last updated: 2026-12-03T07:38:22Z
"""Card 216: every app's top bar lines up exactly (automatic check, James agreed 2026-12-03).
Run:  testing/topbar-align.py http://<host>:<port> [--browser chromium|firefox] [--user NAME]
      (or through the kit: starbase-browser-kit run topbar-align testing/topbar-align.py)
Opens Drive, Photos, Sheets, Docs, Slides, Kanban, Notes and Settings at 1440 and 900 px wide, light and dark, and
reads the box [x, y, width, height] of the logo, the search box and the account picture from the test hook's
`bar_boxes` (recorded only by the shared top bar code: design crate topbar::mark). Fails when any app differs from
Drive by more than 1 px, and prints a table app x part x difference. Apps listed in EXPECTED_DIFFER (with their card)
still print but do not fail; each prints a reminder line. Exit 0 = all line up (or listed), 1 = a difference."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

WIDTHS = (1440, 900)
HEIGHT = 900
PARTS = ("logo", "search", "avatar")
APPS = ("drive", "photos", "sheets", "docs", "slides", "kanban", "notes", "settings")
TOL = 1.0
# Known differences, each with the card that fixes it. Remove the line when the card lands: from then on the
# check fails the moment that app drifts again. A part name, or "*" for the whole bar.
EXPECTED_DIFFER = {
    ("kanban", "*"): "card 213 (Kanban top bar, being fixed)",
    ("notes", "*"): "card 125 (Notes top bar)",
}


def expected(app, part):
    return EXPECTED_DIFFER.get((app, part)) or EXPECTED_DIFFER.get((app, "*"))


def boxes(S):
    return S.snapshot().get("bar_boxes") or {}


def open_app(S, app):
    """Each app the way a person reaches it; returns once its bar was drawn (or after 20 s)."""
    if app in ("drive", "sheets", "docs", "slides"):
        S.open(app)
    elif app == "photos":
        S.open("drive", tab="photos")
    elif app in ("kanban", "notes"):
        S.open("drive"); S.click_text("bar:logo"); S.click_text(f"bar:app:{app}"); time.sleep(2)
    elif app == "settings":
        S.open("drive"); S.click_text("account:avatar", button=3)
        S.wait_for(lambda: "appearance:now" in (S.snapshot().get("targets") or {}), secs=8)
    S.wait_for(lambda: len(boxes(S)) == len(PARTS), secs=20)
    time.sleep(1)  # let the layout settle (fonts, avatar picture)
    return boxes(S)


def diff(a, b):
    """Largest of |dx|, |dy|, |dw|, |dh|, and which one."""
    names = ("x", "y", "w", "h")
    d = [abs(p - q) for p, q in zip(a, b)]
    i = max(range(4), key=lambda k: d[k])
    return d[i], names[i]


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    base = a[0]
    br = a[a.index("--browser") + 1] if "--browser" in a else "chromium"
    user = a[a.index("--user") + 1] if "--user" in a else "ada"
    rows, bad, reminders = [], [], set()
    for theme in ("light", "dark"):
        S = ui.Session(br, base=base, theme=theme)
        try:
            S.sign_in(user)
            for w in WIDTHS:
                S.pg.set_viewport_size({"width": w, "height": HEIGHT})
                got = {}
                for app in APPS:
                    try:
                        got[app] = open_app(S, app)
                    except Exception as e:  # an app that will not open is a failure of its row, not of the run
                        got[app] = {}; print(f"NOTE {app} {w} {theme}: {e}", flush=True)
                ref = got["drive"]
                for app in APPS[1:]:
                    for part in PARTS:
                        r, g = ref.get(part), got[app].get(part)
                        if r is None or g is None:
                            d, what = float("inf"), "missing"
                        else:
                            d, what = diff(r, g)
                        ok = d <= TOL
                        why = expected(app, part)
                        if not ok and why:
                            reminders.add(f"REMINDER {app}: expected to differ until {why}")
                        elif not ok:
                            bad.append((app, part, w, theme))
                        rows.append((app, part, w, theme, "missing" if what == "missing" else f"{d:.1f} ({what})",
                                     "ok" if ok else ("listed" if why else "FAIL"), g))
        finally:
            S.close()
    print(f"{'app':9} {'part':7} {'width':>5} {'theme':5}  {'difference from Drive':22} result  box [x,y,w,h]")
    for app, part, w, theme, d, res, g in rows:
        print(f"{app:9} {part:7} {w:>5} {theme:5}  {d:22} {res:6}  {g}")
    for r in sorted(reminders):
        print(r)
    if bad:
        print("FAIL: top bar differs from Drive in " + ", ".join(sorted({f"{a} {p}" for a, p, _, _ in bad})))
        print("      fix the app, or (only with a card for the fix) add it to EXPECTED_DIFFER")
        sys.exit(1)
    print(f"PASS: logo, search and account picture line up with Drive ({len(rows)} checks, {len(reminders)} listed)")


if __name__ == "__main__":
    main()
