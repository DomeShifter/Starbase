#!/usr/bin/env python3
"""Real-input check of cards 213 + 214: Kanban draws the SAME top bar as Drive and Photos (logo, search box,
account picture in the same place), its search still finds cards by text and number, and Drive no longer
shows a "Photos" mode button beside the picture. Chromium + Firefox, light + dark, 1280 and 640 wide.
Run:  testing/card213-top-bar-input.py TESTN [browsers] [widths, default 1280,640]   (ships itself to the browser box)
Reads home.top (app, search [x, y, w, h], panel_edge) and the targets "workspace:switch" (logo),
"workspace:search" (search box or the narrow window's search icon), "account:avatar".
 1. Drive (My files, a folder with pictures): no "drive:photo_mode" target (card 214). Shot c213-<b>-<t>-<w>-drive.
 2. Photos (home:photos on). Shot ...-photos.
 3. Back to Drive, real clicks: logo (workspace:switch) -> apps:kanban: the board list. home.top.app == "kanban". Shot ...-kanban.
 4. Open a seeded board (numbered cards); shot ...-board.
 5. Logo, search box and picture are within 1 px in Drive, Photos, Kanban list and Kanban board.
 6. Kanban search from the shared box: click kanban:search, type "#2" -> only card 2 shows; "apple" -> only
    the card with that word; clear -> all cards. Wheel-scroll the board (no error).
 7. Stacked shot c213-<b>-<t>-<w>-stack.png: the top 72 px of the four shots, one under the other.
Exit 1 on any FAIL."""
import json, os, subprocess, sys, time
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run

FAILS = []
BOARD = {"numbering": True, "last_number": 3, "archive": [], "columns": [
    {"name": "Next", "limit": None, "cards": [
        {"title": "Buy apple juice", "number": 1, "description": "", "label": "", "due": "", "checklist": []},
        {"title": "Card two", "number": 2, "description": "", "label": "", "due": "", "checklist": []}]},
    {"name": "Done", "limit": None, "cards": [
        {"title": "Old card", "number": 3, "description": "", "label": "", "due": "", "checklist": []}]}]}


def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what, flush=True)
    if not ok:
        FAILS.append(what)
    return ok


def snap(s, key):
    try:
        return s.snapshot(key) or {}
    except Exception:
        return {}


def box(s, name):
    c, z = snap(s, "targets").get(name), snap(s, "target_sizes").get(name)
    if not (c and z):
        return None
    return [round(c[0] - z[0] / 2, 1), round(c[1] - z[1] / 2, 1), round(z[0], 1), round(z[1], 1)]


def near(a, b):
    return bool(a and b) and all(abs(x - y) <= 1 for x, y in zip(a, b))


def bar(s):
    top = snap(s, "home.top")
    check(bool(top), "test hook home.top present")
    return {"app": top.get("app"), "logo": box(s, "workspace:switch"), "search": box(s, "workspace:search"),
            "avatar": box(s, "account:avatar"), "edge": top.get("panel_edge")}


def cards(s):
    k = snap(s, "home.kanban") or {}
    cols = k.get("columns") or []
    out = []
    for t in snap(s, "targets"):
        if t.startswith("kanban:card:"):
            c, r = map(int, t.split(":")[2:4])
            out.append(cols[c]["cards"][r])
    return sorted(out)


def stack(names, out):
    try:
        from PIL import Image
    except ImportError:
        print("INFO no Pillow: stack shot skipped", flush=True)
        return
    ims = [Image.open(f"shots/{n}.png") for n in names if os.path.exists(f"shots/{n}.png")]
    if not ims:
        return
    tops = [im.crop((0, 0, im.width, 72)) for im in ims]
    canvas = Image.new("RGB", (max(t.width for t in tops), 74 * len(tops)), "red")
    for i, t in enumerate(tops):
        canvas.paste(t, (0, 74 * i))
    canvas.save(f"shots/{out}.png")


def run(s, b, theme, w):
    tag = f"c213-{b}-{theme}-{w}"
    s.pg.set_viewport_size({"width": w, "height": 800}); time.sleep(1.5)
    s.open("drive"); time.sleep(2.5)
    s.hook("home:folder", path="ada/Photos"); time.sleep(2)
    check("drive:photo_mode" not in snap(s, "targets"), f"{tag}: Drive shows no Photos mode button (card 214)")
    s.hook("home:folder", path="ada"); time.sleep(2)
    check("drive:photo_mode" not in snap(s, "targets"), f"{tag}: no Photos mode button in My files")
    d = bar(s); s.shot(f"{tag}-drive")
    s.click_text("workspace:switch"); time.sleep(1.2)
    s.click_text("apps:photos"); time.sleep(3)
    p = bar(s); s.shot(f"{tag}-photos")
    check(p["app"] == "photos", f"{tag}: logo -> Photos opens Photos ({p['app']})")
    s.click_text("workspace:switch"); time.sleep(1.2)
    s.click_text("apps:drive"); time.sleep(2.5)
    check(bar(s)["app"] == "drive", f"{tag}: logo -> Drive returns to Drive")
    s.click_text("workspace:switch"); time.sleep(1.2)
    s.click_text("apps:kanban"); time.sleep(3)
    k = bar(s); s.shot(f"{tag}-kanban")
    check(k["app"] == "kanban", f"{tag}: Kanban list drawn by the shared bar ({k['app']})")
    made = s.pg.evaluate("""b => fetch('api/files?name=c213-'+Date.now()+'.kanban&folder=&as_is=1', {method:'POST', body: b}).then(r => r.json())""", json.dumps(BOARD))
    s.open(path=f"/?test&board={made['id']}")
    s.wait_for(lambda: len(cards(s)) == 3, secs=30)
    kb = bar(s); s.shot(f"{tag}-board")
    check(kb["app"] == "kanban", f"{tag}: Kanban board drawn by the shared bar ({kb['app']})")
    for name, t in (("photos", p), ("kanban list", k), ("kanban board", kb)):
        for part in ("logo", "search", "avatar"):
            check(near(t[part], d[part]), f"{tag}: {part} in {name} {t[part]} == Drive {d[part]}")
    stack([f"{tag}-{n}" for n in ("drive", "photos", "kanban", "board")], f"{tag}-stack")
    if w >= 760:
        for q, want in (("#2", ["Card two"]), ("apple", ["Buy apple juice"]), ("", ["Buy apple juice", "Card two", "Old card"])):
            s.click_text("kanban:search"); s.key("ctrl+a"); s.key("BackSpace")
            if q:
                subprocess.run(["xdotool", "type", "--delay", "60", q])
            time.sleep(1.5)
            check(cards(s) == want, f"{tag}: Kanban search {q!r} -> {cards(s)}")
    # Smoke: click into the board itself (double-click a card), type a new title, Enter.
    c = snap(s, "targets").get("kanban:card:1:0")
    if check(bool(c), f"{tag}: card target kanban:card:1:0 present"):
        s._at(c[0], c[1]); subprocess.run(["xdotool", "click", "--repeat", "2", "--delay", "80", "1"], check=True)
        time.sleep(1)
        s.key("ctrl+a"); subprocess.run(["xdotool", "type", "--delay", "60", "Old card x"]); s.key("Return"); time.sleep(1.5)
        check("Old card x" in cards(s), f"{tag}: typing in the board renamed a card -> {cards(s)}")
    s._at(w / 2, 450)
    for _ in range(3):
        subprocess.run(["xdotool", "click", "5"], check=True); time.sleep(0.2)
    check(len(cards(s)) == 3, f"{tag}: board still shows its cards after a wheel scroll")


def main():
    a = [x for x in sys.argv[1:] if x != "--remote"]
    widths = [int(x) for x in next((x for x in a[1:] if x[0].isdigit()), "1280,640").split(",")]
    testn, browsers = int(a[0]), ([x for x in a[1:] if not x[0].isdigit()] or ["chromium", "firefox"])
    for b in browsers:
        for theme in ("light", "dark"):
            with Session(b, testn=testn, outdir="shots", theme=theme) as s:
                s.sign_in("ada")
                for w in widths:
                    run(s, b, theme, w)
    print("ALL PASS" if not FAILS else f"{len(FAILS)} FAIL", flush=True)
    sys.exit(1 if FAILS else 0)


if __name__ == "__main__":
    if "--remote" in sys.argv: main()
    else: sys.exit(ship_and_run(os.path.abspath(__file__), sys.argv[1:], "/tmp/c213",
                                shots_to=os.path.expanduser("~/.cache/starbase-shots/" + os.environ.get("SHOTS", "b213"))))
