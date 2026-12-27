"""Card 625: one click switches between Emoji and Special characters, also when the mouse moves a little while the button is down.
Own test server only. The panel's own drag area once lay under the buttons: such a click moved the panel and did nothing else."""
import os, subprocess, sys, time
from starbase_ui import Session

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada", "bob"]}
fails, seen = [], 0


def check(name, ok, detail=""):
    global seen
    seen += 1
    print(("PASS " if ok else "FAIL ") + name + ("" if ok else f"  ({str(detail)[:300]})"), flush=True)
    if not ok:
        fails.append(name)


def panel(s):
    return s.snapshot("characters") or {}


def press(s, x, y, dx, dy=0):
    """Down at x, y, then dx, dy further, then up: each as the browser sends it."""
    m = s.pg.mouse
    m.move(x - 30, y + 60); m.move(x, y, steps=4); time.sleep(0.2)
    m.down(); time.sleep(0.06)
    if dx or dy:
        m.move(x + dx, y + dy, steps=2 if abs(dx) < 5 else 10); time.sleep(0.06)
    m.up(); time.sleep(0.6)


def open_menu(s):
    s.click_text("menu:Insert"); time.sleep(0.6)
    s.click_text("Emoji")
    s.wait_for(lambda: panel(s).get("open"), 10, 0.2)
    time.sleep(0.6)


def checks(s):
    with s.setup():
        s.sign_in("ada", "adapassword")
        s.open("docs")
        s.click_xy(640, 600, name="the page")
        open_menu(s)
    # From the panel's left edge; the X from its right edge. All in the middle of the top row.
    spots = {"Emoji": 45, "Special characters": 160}
    for slip in (0, 2):
        for half in ("Special characters", "Emoji", "Special characters", "Emoji"):
            before = panel(s)["rect"]
            press(s, before[0] + spots[half], before[1] + 28, slip)
            p = panel(s)
            check(f"moved by {slip}: one click opens {half}, the panel stays", p["half"] == half and p["rect"] == before, (p["half"], before, p["rect"]))
    subprocess.run(["xdotool", "type", "--delay", "50", "s"], check=True); time.sleep(0.6)
    check("a letter then goes into the search", panel(s).get("query") == "s" and not (s.snapshot("text") or "").strip(), (panel(s).get("query"), s.snapshot("text")))
    r = panel(s)["rect"]
    press(s, r[0] + r[2] - 80, r[1] + 28, -60, 40)
    now = panel(s)["rect"]
    check("the free part of the top row still moves the panel", abs(now[0] - r[0] + 60) <= 2 and abs(now[1] - r[1] - 40) <= 2, (r, now))
    press(s, now[0] + now[2] - 32, now[1] + 28, 2)
    check("moved by 2: one click on the X closes", not panel(s).get("open"), panel(s).get("rect"))


with Session(None, outdir=os.environ.get("SBK_SHOTS", "shots"), base=os.environ.get("SBK_BASE")) as s:
    checks(s)
    s.shot(f"end-{s.br}")
print(f"{seen - len(fails)} of {seen} passed", flush=True)
sys.exit(1 if fails else 0)
