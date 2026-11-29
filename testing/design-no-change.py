"""Real-input proof for card #50 (crates/design, "no visible change"): every app looks exactly as on main.
Screenshots Drive, Photos, Kanban, Sheets, Docs and Slides on the base server (main) and on the test
server, in light and dark (the browser's colour preference), Chromium and Firefox, then compares each
pair with ImageMagick (`magick compare -metric AE`, pixels that differ). Expect 0 everywhere, apart from
moving things (a blinking caret, a clock, "Saved just now"): explain any non-zero pair from the images.
Needs ~/.claude/tools/starbase_ui.py, a signed-in user "ada" with at least one file in Drive (seed.py --set docs).
Run: python3 testing/design-no-change.py --testn 48 --basen 55 [--shots DIR]   (ships itself to the build box)."""
import os
import subprocess
import sys

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, ".")
import starbase_ui as ui  # noqa: E402

# Kanban first: after the Photos tab was opened Drive remembers it and shows no "New" button
APPS = [("kanban", None), ("drive", None), ("photos", "photos"), ("sheets", None), ("docs", None), ("slides", None)]


def shots(br, theme, testn, tag):
    out = {}
    with ui.Session(br, testn=testn, theme=theme, outdir="shots") as s:
        s.sign_in("ada")
        for app, tab in APPS:
            try:
                if app == "kanban":  # a board has no tab: make one with a fixed name, as a person would
                    s.open("drive")
                    s.wait_text("New")
                    s.click_text("New")
                    s.click_text("New Kanban board")
                    s.click_text("kanban:board-name")
                    s.pg.keyboard.type(f"Design {br} {theme}")  # fixed per browser+theme: same on both servers, never a repeat
                    s.click_text("kanban:create")
                    s.wait_text("kanban:add:0")
                elif app in ("drive", "photos"):
                    s.open("drive", tab=tab)
                else:
                    s.open(app)
                s.key("Escape")
                out[app] = s.shot(f"{br}-{theme}-{app}-{tag}")
            except Exception as e:  # one app failing must not hide the others
                print(f"{br} {theme} {app} {tag}: could not open ({e})", flush=True)
    return out


def ae(a, b):
    # The Drive sidebar's "x KB used of y GB free" line depends on the server's data, not on design: blank it in
    # copies of both shots (a 260x35 box at the left edge, 585-620 px down: the line sits at ~600 px in the 1280x800 shot).
    m = []
    for f in (a, b):
        g = f.replace(".png", "-m.png")
        subprocess.run(["magick", f, "-fill", "black", "-draw", "rectangle 0,585 260,620", g], check=True)
        m.append(g)
    a, b = m
    r = subprocess.run(["magick", "compare", "-metric", "AE", a, b, "null:"], capture_output=True, text=True)
    try:
        return int(float(r.stderr.split()[0]))
    except (ValueError, IndexError):
        return -1


def run(br, testn, basen):
    ok = True
    for theme in ("light", "dark"):
        base = shots(br, theme, basen, "base")  # a second test server built from clean main, seeded the same way (never the shared :3099)
        test = shots(br, theme, testn, "test")
        for app, _ in APPS:
            if app in base and app in test:
                n = ae(base[app], test[app])
                ok &= n == 0
                print(f"{br} {theme} {app}: AE={n}", flush=True)
            else:
                ok = False
    return ok


if __name__ == "__main__":
    a = sys.argv
    testn = int(a[a.index("--testn") + 1])
    basen = int(a[a.index("--basen") + 1])
    if "--remote" in a:
        sys.exit(0 if all([run(b, testn, basen) for b in ("chromium", "firefox")]) else 1)
    out = a[a.index("--shots") + 1] if "--shots" in a else None
    sys.exit(ui.ship_and_run(__file__, ["--testn", str(testn), "--basen", str(basen)], rd="/tmp/dsg-design", shots_to=out))
