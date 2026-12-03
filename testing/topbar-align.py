#!/usr/bin/env python3
# Last updated: 2026-12-03T07:38:22Z
"""Card 216: every app's top bar lines up exactly (automatic check, James agreed 2026-12-03).
Run:  testing/topbar-align.py http://<host>:<port> [--browser chromium|firefox] [--user NAME]
      (or through the kit: starbase-browser-kit run topbar-align testing/topbar-align.py)
Opens Drive, Photos, Sheets, Docs, Slides, Kanban, Notes and Settings at 1440 and 900 px wide, light and dark, and
reads the box [x, y, width, height] of the logo, the search box and the account picture from the test hook's
`bar_boxes` (recorded only by the shared top bar code: design crate topbar::mark). Fails when any app differs from
Drive by more than 1 px, and prints a table app x part x difference. Apps listed in EXPECTED_DIFFER (with their card)
still print but do not fail; each prints a reminder line. Exit 0 = all line up (or listed), 1 = a difference.
Document editors (Docs, Slides, Sheets editor): their 32 px "Search menus" pill is a different control by design (lead
decision 2026-12-03), so there only the logo and the account picture are compared; the search box is compared on the
app home pages (Drive, Photos, Kanban, Notes, Settings). A part that cannot be read is a FAIL, never a pass.
Smoke (card 109): in Drive, typing in the search box filters the list and the wheel scrolls the file list.
Screenshots: shots/<browser>-<theme>-<width>-<app>.png (copied to ~/.cache/starbase-shots/b216 when run locally)."""
import os, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui

WIDTHS = (1440, 900)
HEIGHT = 900
PARTS = ("logo", "search", "avatar")
APPS = ("drive", "photos", "sheets", "docs", "slides", "kanban", "notes", "settings")
TOL = 1.0
EDITORS = ("docs", "slides", "sheets")  # their search pill differs by design: compare logo + avatar only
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


def launcher():
    shots = os.path.expanduser("~/.cache/starbase-shots/b216")
    sys.exit(ui.ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/topbar-align", pyname="p.py", shots_to=shots))


def smoke(S, br):
    """Card 109: click into Drive's main content, type, wheel-scroll; each must take effect. Returns failures."""
    bad = []
    files = lambda: (S.snapshot().get("home") or {}).get("files") or []
    # enough rows to overflow a short window, two of them matching the search (folders: no file content needed)
    for n in [f"Smoke row {i:02}" for i in range(16)] + ["Budget alpha", "Budget beta"]:
        S.ctx.request.post(S.base + "/api/folders?name=" + n.replace(" ", "%20"))
    S.open("drive"); S.wait_for(lambda: len(files()) > 0, secs=20)
    if not files():
        return [f"smoke {br}: Drive shows no files (seed test data first): cannot check"]
    S.pg.set_viewport_size({"width": 1280, "height": 420}); time.sleep(1)
    y0 = files()[0]["rect"][1]
    S.pg.mouse.move(700, 300); S.pg.mouse.wheel(0, 300); time.sleep(0.8)
    y1 = files()[0]["rect"][1]
    print(f"smoke {br}: wheel moved the first file row {y0} -> {y1}", flush=True)
    if y1 == y0: bad.append(f"smoke {br}: the wheel did not scroll Drive's file list")
    S.pg.mouse.wheel(0, -600); time.sleep(0.5)
    S.pg.set_viewport_size({"width": 1280, "height": 800}); time.sleep(1)
    n0 = len(files())
    S.click_text("drive:search"); S.pg.keyboard.type("Budg", delay=30); time.sleep(1.2)
    names = [f["name"] for f in files()]
    print(f"smoke {br}: typing 'Budg' in search: {n0} -> {len(names)} files {names[:4]}", flush=True)
    if not names or len(names) >= n0 or not all("budg" in n.lower() for n in names):
        bad.append(f"smoke {br}: typing in Drive search did not filter the list ({n0} -> {names})")
    return bad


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
                        S.pg.screenshot(path=f"shots/{br}-{theme}-{w}-{app}.png")
                    except Exception as e:  # an app that will not open is a failure of its row, not of the run
                        got[app] = {}; print(f"NOTE {app} {w} {theme}: {e}", flush=True)
                ref = got["drive"]
                for app in APPS[1:]:
                    for part in PARTS:
                        r, g = ref.get(part), got[app].get(part)
                        if part == "search" and app in EDITORS:
                            rows.append((app, part, w, theme, "-", "by design", g))
                            if g is None: bad.append((app, "search (not drawn)", w, theme))
                            continue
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
            if theme == "light":
                smokebad = smoke(S, br)
                for m in smokebad: print("FAIL " + m, flush=True)
                bad += [("drive", m, 0, theme) for m in smokebad]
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
    print("smoke: pass")
    print(f"PASS: logo, search and account picture line up with Drive ({len(rows)} checks, {len(reminders)} listed)")


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: launcher()
