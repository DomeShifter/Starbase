#!/usr/bin/env python3
"""Real input for card 171 slice 2: a writer edits a Kanban card's notes as a page (switch ?notes=rich).
Run: python3 testing/kanban-notes-edit-input.py --testn N [--browser chromium|firefox]
ada seeds a board with one card (a line, a blank line, two bullets), opens it with ?notes=rich and:
clicks at the end of the notes, types fast (é and emoji included), none lost; Enter splits a line and
Backspace joins it again; Shift+arrows select across two blocks and Backspace deletes them; Ctrl+Z / Ctrl+Y
step back and forward; Save, reopen: the text reads exactly as typed. Without the switch the old box is
unchanged (no rich editor). Smoke: wheel over the box. Light and dark, 1280 and 640.
Shots in ~/.cache/starbase-shots/k171b (compare with card171-mock r2-1 / r2-3).
Keep at merge: yes (slice 3 and 4 extend it)."""
import argparse
import os
import sys
from uuid import uuid4

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

NOTE = "Intro line\n\n- alpha\n- beta\n"
FAST = "Quick brown fox é🎉 jumps over 0123456789 " * 5
MOD = "Meta" if sys.platform == "darwin" else "Control"


def dig(d, path):
    for k in path.split("."):
        d = d.get(k) if isinstance(d, dict) else None
    return d


def rich(s):
    return dig(s.snapshot() or {}, "home.kanban.richNote") or {}


def check(br, testn):
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True)

    name = f"Edit {uuid4().hex[:6]}"
    for theme in ("light", "dark"):
        with Session(br, testn=testn, theme=theme) as s:
            s.sign_in("ada")
            root = s.base + "/api/files"
            if theme == "light":
                s.open("drive")
                s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
                s.pg.keyboard.type(name); s.click_text("kanban:create")
                assert s.wait_text("kanban:save:saved")

            def seed():
                row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
                api = root + "/" + row["id"]
                data = s.pg.request.get(api).json()
                data["columns"][0]["cards"] = [{"title": "Edit me", "number": None, "description": NOTE, "label": "", "due": "", "checklist": []}]
                ok = s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
                return row["id"], api, ok

            for w, h in ((1280, 800), (640, 480)):
                fid, api, ok = seed()
                rec(f"{theme} {w}: card seeded", ok)
                tag = f"{theme} {w}"
                s.pg.set_viewport_size({"width": w, "height": h})
                s.pg.goto(s.base + f"/?board={fid}&test&notes=rich", wait_until="commit")
                s.pg.wait_for_function("window.starsheets", timeout=180000)
                assert s.wait_text("kanban:card:0:0", secs=60), "board did not open"
                s.click_text("kanban:expand:0:0")
                rec(f"{tag}: notes box shows", s.wait_text("kanban:card-description"))
                r0 = rich(s)
                rec(f"{tag}: rich editor on", r0.get("on") and r0.get("plain") == "Intro line\n\nalpha\nbeta", r0.get("plain"))
                box = dig(s.snapshot() or {}, "home.kanban.cardWindow.notes")
                # Click near the bottom right of the box: the caret goes to the end of the last line.
                s.pg.mouse.click(box[0] + box[2] - 20, box[1] + box[3] - 20)
                s.pg.wait_for_timeout(300)
                r1 = rich(s)
                rec(f"{tag}: click places the caret at the end", r1.get("focused") and r1.get("caret") == [3, 4], r1.get("caret"))
                s.pg.keyboard.type(FAST, delay=0)
                s.pg.wait_for_timeout(600)
                r2 = rich(s)
                want = "Intro line\n\nalpha\nbeta" + FAST
                rec(f"{tag}: {len(FAST)} fast characters, none lost", r2.get("plain") == want, (r2.get("plain") or "")[-60:])
                s.shot(f"c171b-{br}-{theme}-{w}-typed")
                # Enter splits the bullet, Backspace joins it again.
                for _ in range(4):
                    s.pg.keyboard.press("ArrowLeft")
                s.pg.keyboard.press("Enter")
                s.pg.wait_for_timeout(300)
                r3 = rich(s)
                rec(f"{tag}: Enter makes a new item", r3.get("blocks") == r2.get("blocks", 0) + 1 and r3.get("caret") == [4, 0], (r3.get("blocks"), r3.get("caret")))
                s.pg.keyboard.press("Backspace")
                s.pg.wait_for_timeout(300)
                r4 = rich(s)
                rec(f"{tag}: Backspace joins it back", r4.get("plain") == want and r4.get("blocks") == r2.get("blocks"), r4.get("caret"))
                # Up into "alpha" (the typed line wraps), End, then Shift+Right x3 selects across two blocks.
                for _ in range(12):
                    if rich(s).get("caret", [0])[0] == 2:
                        break
                    s.pg.keyboard.press("ArrowUp")
                    s.pg.wait_for_timeout(100)
                s.pg.keyboard.press("End")
                for _ in range(3):
                    s.pg.keyboard.press("Shift+ArrowRight")
                s.pg.wait_for_timeout(200)
                r5 = rich(s)
                rec(f"{tag}: Shift+arrows select across two blocks", r5.get("anchor") == [2, 5] and r5.get("caret") == [3, 2], (r5.get("anchor"), r5.get("caret")))
                s.pg.keyboard.press("Backspace")
                s.pg.wait_for_timeout(300)
                r6 = rich(s)
                rec(f"{tag}: the selection is deleted, the two blocks joined", r6.get("blocks") == r2.get("blocks", 0) - 1 and r6.get("caret") == r6.get("anchor"), (r6.get("blocks"), r6.get("plain", "")[-40:]))
                s.pg.keyboard.press(f"{MOD}+z")
                s.pg.wait_for_timeout(300)
                rec(f"{tag}: Ctrl+Z brings it back", rich(s).get("plain") == want, rich(s).get("plain", "")[-40:])
                s.pg.keyboard.press(f"{MOD}+y")
                s.pg.wait_for_timeout(300)
                rec(f"{tag}: Ctrl+Y deletes it again", rich(s).get("plain") == r6.get("plain"))
                s.pg.keyboard.press(f"{MOD}+z")
                s.pg.wait_for_timeout(300)
                final = rich(s).get("plain")
                rec(f"{tag}: Ctrl+Z again", final == want)
                # Smoke: the wheel over the box scrolls without changing text.
                s.pg.mouse.move(box[0] + box[2] / 2, box[1] + box[3] / 2)
                s.pg.mouse.wheel(0, 300)
                s.pg.wait_for_timeout(300)
                rec(f"{tag}: wheel changes no text", rich(s).get("plain") == final)
                s.click_text("kanban:save-card")
                rec(f"{tag}: Save returns to the board", s.wait_text("kanban:card:0:0", secs=20))
                s.pg.wait_for_timeout(1500)
                stored = s.pg.request.get(api).json()["columns"][0]["cards"][0]["description"]
                rec(f"{tag}: stored note keeps the untouched start byte for byte", stored.startswith("Intro line\n\n- alpha\n"), stored[:40])
                s.click_text("kanban:expand:0:0")
                s.wait_text("kanban:card-description")
                s.pg.wait_for_timeout(500)
                again = rich(s)
                rec(f"{tag}: reopened, text exactly as typed", again.get("plain") == want and again.get("undo") == 0, (again.get("plain") or "")[-40:])
                s.shot(f"c171b-{br}-{theme}-{w}-reopened")
                s.click_text("kanban:card-close")
                s.wait_text("kanban:card:0:0", secs=20)
            # Switch off: the old notes box, no rich editor.
            s.pg.set_viewport_size({"width": 1280, "height": 800})
            s.pg.goto(s.base + f"/?board={fid}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            assert s.wait_text("kanban:card:0:0", secs=60)
            s.click_text("kanban:expand:0:0")
            rec(f"{theme}: switch off shows the notes box", s.wait_text("kanban:card-description"))
            rec(f"{theme}: switch off has no rich editor", dig(s.snapshot() or {}, "home.kanban.richNote") is None)
            desc0 = dig(s.snapshot() or {}, "home.kanban.cardEdit.description") or ""
            s.click_text("kanban:card-description")
            s.pg.keyboard.type("x")
            s.pg.wait_for_timeout(300)
            desc = dig(s.snapshot() or {}, "home.kanban.cardEdit.description") or ""
            rec(f"{theme}: switch off, the old box still takes typing", len(desc) == len(desc0) + 1 and desc.count("x") == desc0.count("x") + 1, desc[-20:])
            s.click_text("kanban:card-close")
    print("RESULT", "PASS" if all(res) else "FAIL", flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", choices=("chromium", "firefox"))
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-kanban-notes-edit", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k171b")))
    ok = all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
