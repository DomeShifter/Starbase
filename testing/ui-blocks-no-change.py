"""Real-input check for card #80 (house pieces now drawn by starbase_design::ui): screens look the same as on
main, or closer to the design guide, and nothing is broken. Unlike design-no-change.py the pixels may differ a
little (button labels are now centred, a greyed main button is a soft grey), so this script puts each base/test
pair side by side (base left, test right) for a person to look at, and prints the AE count as a hint.
Scenes, each in Chromium + Firefox, light + dark:
  drive-new     Drive, the New menu open (menu rows, icons, widths)
  drive-menu    Drive, right-click on the first file (shortcut column right, greyed rows, Move to bin last)
  drive-empty   Drive, inside a new empty folder (empty page: icon, title, hint, blue button)
  photos-empty  Photos tab on an empty folder (empty page)
  settings      Settings (buttons)
  sheets-dlg    Sheets, Find and replace (Ctrl+H) dialog (dialog buttons: Cancel left of the main one, right-aligned)
Needs ~/.claude/tools/starbase_ui.py, user "ada" with files in Drive (seed.py --set docs) on BOTH servers.
Run: python3 testing/ui-blocks-no-change.py --testn 30 --basen <main server n> [--which base|test|both|pairs] [--shots DIR]"""
import os
import subprocess
import sys

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, ".")
import starbase_ui as ui  # noqa: E402

SCENES = ["drive-new", "drive-menu", "drive-empty", "photos-empty", "settings", "sheets-dlg"]


if "--only" in sys.argv:  # a comma list of scenes, to redo some
    SCENES = sys.argv[sys.argv.index("--only") + 1].split(",")


def scene(s, name, br, theme):
    folder = f"Empty {br} {theme}"  # fixed per browser+theme: the same on both servers
    if name == "drive-new":
        s.open("drive")
        s.wait_text("New")
        s.click_text("New")
    elif name == "drive-menu":
        s.open("drive")
        s.wait_text("New")
        s.click_text("item:Savings.csv", button=3)  # a file card: hook target rect, not a guessed position
    elif name == "drive-empty":
        s.open("drive")
        s.wait_text("New")
        s.click_text("New")
        s.click_text("New folder")
        s.pg.keyboard.type(folder)
        s.key("Return")
        s.double_click_text(f"item:{folder}")  # real double-click opens it
    elif name == "photos-empty":
        s.open("drive")  # drive-empty made the folder; open it again, then switch to the Photos view
        s.wait_text(f"item:{folder}")
        s.double_click_text(f"item:{folder}")
        s.hook("home:photos", on=True)
        s.wait_text("Show this folder as photos?")  # the empty page, not the spinner
    elif name == "settings":
        s.open("drive")  # Settings has no URL of its own: open it from the avatar menu at the top right
        s.wait_text("New")
        s.click_text("account:avatar")
        s.click_text("Settings…")  # the menu row's label, with the ellipsis
    elif name == "sheets-dlg":
        s.open("sheets")
        s.key("Control+h")


def shots(br, theme, testn, tag):
    out = {}
    with ui.Session(br, testn=testn, theme=theme, outdir="shots") as s:
        s.sign_in("ada")
        for name in SCENES:
            try:
                scene(s, name, br, theme)
                out[name] = s.shot(f"{br}-{theme}-{name}-{tag}")
                s.key("Escape")
            except Exception as e:  # one scene failing must not hide the others
                print(f"{br} {theme} {name} {tag}: could not show ({e})", flush=True)
    return out


def pair(a, b, name):
    side = a.replace("-base.png", "-pair.png")
    subprocess.run(["magick", a, b, "+append", side], check=True)
    r = subprocess.run(["magick", "compare", "-metric", "AE", a, b, "null:"], capture_output=True, text=True)
    try:
        n = int(float(r.stderr.split()[0]))
    except (ValueError, IndexError):
        n = -1
    print(f"{name}: AE={n} side by side: {os.path.basename(side)}", flush=True)


def run(br, testn, basen, which):
    """which: base = only the main-server shots, test = only the branch shots (the shot files stay in `shots`), both = shoot both
    and write the side-by-side pairs. One test server (TESTN) can serve main first, then the branch: run base, `up` the
    branch on the same n, run test, then `--which pairs`."""
    ok = True
    for theme in ("light", "dark"):
        base = shots(br, theme, basen, "base") if which in ("base", "both") else {}
        test = shots(br, theme, testn, "test") if which in ("test", "both") else {}
        for name in SCENES if which in ("both", "pairs") else []:
            if which == "pairs":
                a, b = f"shots/{br}-{theme}-{name}-base.png", f"shots/{br}-{theme}-{name}-test.png"
                if os.path.exists(a) and os.path.exists(b):
                    pair(a, b, f"{br} {theme} {name}")
                else:
                    print(f"{br} {theme} {name}: missing shot", flush=True)
                    ok = False
            elif name in base and name in test:
                pair(base[name], test[name], f"{br} {theme} {name}")
            else:
                ok = False
    return ok


if __name__ == "__main__":
    a = sys.argv
    testn = int(a[a.index("--testn") + 1])
    basen = int(a[a.index("--basen") + 1])
    which = a[a.index("--which") + 1] if "--which" in a else "both"
    if "--remote" in a:
        sys.exit(0 if all([run(b, testn, basen, which) for b in ("chromium", "firefox")]) else 1)
    out = a[a.index("--shots") + 1] if "--shots" in a else None
    sys.exit(ui.ship_and_run(__file__, ["--testn", str(testn), "--basen", str(basen), "--which", which] + (["--only", a[a.index("--only") + 1]] if "--only" in a else []), rd="/tmp/bb80-blocks", shots_to=out))
