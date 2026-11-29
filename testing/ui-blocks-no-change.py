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
Run: python3 testing/ui-blocks-no-change.py --testn 30 --basen <main server n> [--shots DIR]"""
import os
import subprocess
import sys

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
sys.path.insert(0, ".")
import starbase_ui as ui  # noqa: E402

SCENES = ["drive-new", "drive-menu", "drive-empty", "photos-empty", "settings", "sheets-dlg"]


def scene(s, name, br, theme):
    folder = f"Empty {br} {theme}"  # fixed per browser+theme: the same on both servers
    if name == "drive-new":
        s.open("drive")
        s.wait_text("New")
        s.click_text("New")
    elif name == "drive-menu":
        s.open("drive")
        s.wait_text("New")
        s.right_click_xy(520, 260)  # the first row of the file list
    elif name == "drive-empty":
        s.open("drive")
        s.wait_text("New")
        s.click_text("New")
        s.click_text("New folder")
        s.pg.keyboard.type(folder)
        s.key("Enter")
        s.click_text(folder)
        s.click_text(folder)  # double-click opens it
    elif name == "photos-empty":
        s.open("drive")  # drive-empty made the folder; open it again, then switch to the Photos view
        s.wait_text(folder)
        s.click_text(folder)
        s.click_text(folder)
        s.hook("home:photos", on=True)
    elif name == "settings":
        s.open("drive")  # Settings has no URL of its own: open it from the avatar menu at the top right
        s.wait_text("New")
        s.click_xy(1250, 28)
        s.click_text("Settings")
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


def run(br, testn, basen):
    ok = True
    for theme in ("light", "dark"):
        base = shots(br, theme, basen, "base")
        test = shots(br, theme, testn, "test")
        for name in SCENES:
            if name in base and name in test:
                pair(base[name], test[name], f"{br} {theme} {name}")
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
    sys.exit(ui.ship_and_run(__file__, ["--testn", str(testn), "--basen", str(basen)], rd="/tmp/bb80-blocks", shots_to=out))
