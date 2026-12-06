#!/usr/bin/env python3
"""Real input for card 171 slice 4: link chip, Ctrl+K link form, spell underline, editor on by default.
Run: python3 testing/kanban-notes-link-input.py --testn N [--browser chromium|firefox]
ada seeds a card whose note has one link; with real keys and clicks (no ?notes=rich needed any more):
the caret goes inside the link and the chip shows under it (inside the notes box, also at 640 wide);
Edit opens the form and Apply changes words and address; Ctrl+Z undoes it; Remove link keeps the words
and Ctrl+Z puts the link back; selecting "now" and Ctrl+K opens the form (address without https:// gets
it) and Enter makes the link; a misspelt typed word gets a red underline; the wheel over the box changes
no text; Done stores the exact Markdown. Light 1280x800 and dark 640x480.
Shots in ~/.cache/starbase-shots/k171d (compare with card171-mock r2-5-link-*).
Keep at merge: yes."""
import argparse
import os
import sys
from uuid import uuid4

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

MOD = "Meta" if sys.platform == "darwin" else "Control"
START = "See [the quote](https://quotes.example.org/badges-4471) now"
WANT = "See [the quote](https://quotes.example.org/badges-4471) [now](https://example.org/now) wrngg"


def dig(d, path):
    for k in path.split("."):
        d = d.get(k) if isinstance(d, dict) else None
    return d


def rich(s):
    return dig(s.snapshot() or {}, "home.kanban.richNote") or {}


def part(r, name):
    for p in r.get("parts") or []:
        if p.get("name") == name:
            return p.get("rect")
    return None


def check(br, testn):
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True)

    name = f"Lnk {uuid4().hex[:6]}"
    for theme, w, h in (("light", 1280, 800), ("dark", 640, 480)):
        tag = f"{theme} {w}"
        with Session(br, testn=testn, theme=theme) as s:
            s.sign_in("ada")
            root = s.base + "/api/files"
            s.open("drive")
            assert s.wait_text("New", secs=60), "Drive did not show New"
            s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
            s.pg.keyboard.type(name + theme); s.click_text("kanban:create")
            assert s.wait_text("kanban:save:saved")
            row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + theme + ".kanban")
            api = root + "/" + row["id"]
            data = s.pg.request.get(api).json()
            data["columns"][0]["cards"] = [{"title": "Links", "number": None, "description": START, "label": "", "due": "", "checklist": []}]
            rec(f"{tag}: card seeded", s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok)
            s.pg.set_viewport_size({"width": w, "height": h})
            s.pg.goto(s.base + f"/?board={row['id']}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            assert s.wait_text("kanban:card:0:0", secs=60), "board did not open"
            s.click_text("kanban:expand:0:0")
            rec(f"{tag}: the page editor is on without any switch", s.wait_text("kanban:note-tool:bold", secs=15) and s.wait_text("kanban:note-tool:link", secs=3) or s.wait_text("kanban:note-tool:more", secs=3))
            box = dig(s.snapshot() or {}, "home.kanban.cardWindow.notes")

            def key(k, wait=300):
                s.pg.keyboard.press(k)
                s.pg.wait_for_timeout(wait)
                return rich(s)

            s.pg.mouse.click(box[0] + box[2] - 20, box[1] + box[3] - 20)
            s.pg.wait_for_timeout(300)
            key(f"{MOD}+Home")
            for _ in range(8):
                s.pg.keyboard.press("ArrowRight")
            r = key("ArrowRight", 400)
            rec(f"{tag}: caret inside the link shows the chip", r.get("link") == "https://quotes.example.org/badges-4471" and part(r, "link-chip") is not None, (r.get("link"), r.get("caret")))
            c = part(r, "link-chip") or [0, 0, 0, 0]
            rec(f"{tag}: the chip is inside the notes box", c[0] >= box[0] - 1 and c[0] + c[2] <= box[0] + box[2] + 1, (c, box))
            rec(f"{tag}: chip has Open, Edit and Remove link", all(part(r, f"link-{n}") for n in ("open", "edit", "remove")))
            s.shot(f"c171d-{br}-{theme}-{w}-chip")
            s.click_text("kanban:note-link-edit")
            r = rich(s)
            rec(f"{tag}: Edit opens the form", r.get("form") and part(r, "link-text") and part(r, "link-url"), r.get("form"))
            s.click_text("kanban:note-link-text"); s.pg.keyboard.press(f"{MOD}+a"); s.pg.keyboard.type("price")
            s.click_text("kanban:note-link-url"); s.pg.keyboard.press(f"{MOD}+a"); s.pg.keyboard.type("p.example.org/x")
            s.click_text("kanban:note-link-apply")
            s.pg.wait_for_timeout(400)
            r = rich(s)
            rec(f"{tag}: Apply changes the words", r.get("plain") == "See price now" and not r.get("form"), r.get("plain"))
            r = key(f"{MOD}+z")
            rec(f"{tag}: Ctrl+Z undoes the edit", r.get("plain") == "See the quote now", r.get("plain"))
            r = rich(s)
            rec(f"{tag}: the link is back after Ctrl+Z", r.get("link") == "https://quotes.example.org/badges-4471", r.get("link"))
            s.click_text("kanban:note-link-remove")
            s.pg.wait_for_timeout(400)
            r = rich(s)
            rec(f"{tag}: Remove link keeps the words", r.get("plain") == "See the quote now" and r.get("link") is None, (r.get("plain"), r.get("link")))
            r = key(f"{MOD}+z")
            rec(f"{tag}: Ctrl+Z puts the link back", r.get("link") == "https://quotes.example.org/badges-4471", r.get("link"))
            # Select "now", Ctrl+K, an address without https://, Enter.
            key("End")
            for _ in range(3):
                s.pg.keyboard.press("Shift+ArrowLeft")
            r = key(f"{MOD}+k")
            rec(f"{tag}: Ctrl+K opens the form with the selected words", r.get("form") and r.get("plain") == "See the quote now", r.get("form"))
            s.click_text("kanban:note-link-url"); s.pg.keyboard.type("example.org/now"); s.pg.keyboard.press("Enter")
            s.pg.wait_for_timeout(500)
            r = rich(s)
            rec(f"{tag}: Enter makes the link", not r.get("form") and r.get("plain") == "See the quote now", (r.get("form"), r.get("plain")))
            # Smoke: click the main content, type, wheel.
            s.pg.mouse.click(box[0] + box[2] - 20, box[1] + box[3] - 20)
            s.pg.wait_for_timeout(300)
            key("End")
            s.pg.keyboard.type(" wrngg")
            s.pg.wait_for_timeout(600)
            r = rich(s)
            rec(f"{tag}: typing after the link works", (r.get("plain") or "").endswith(" wrngg"), r.get("plain"))
            ok = False
            for _ in range(20):
                if any(x.get("word") == "wrngg" for x in rich(s).get("spelling") or []):
                    ok = True
                    break
                s.pg.wait_for_timeout(500)
            rec(f"{tag}: the misspelt word is underlined", ok, rich(s).get("spelling"))
            s.shot(f"c171d-{br}-{theme}-{w}-spell")
            before = rich(s).get("plain")
            s.pg.mouse.move(box[0] + box[2] / 2, box[1] + box[3] / 2)
            s.pg.mouse.wheel(0, 300)
            s.pg.wait_for_timeout(300)
            rec(f"{tag}: wheel changes no text", rich(s).get("plain") == before)
            s.click_text("kanban:save-card")
            rec(f"{tag}: Done returns to the board", s.wait_text("kanban:card:0:0", secs=20))
            stored = ""
            for _ in range(20):
                stored = s.pg.request.get(api).json()["columns"][0]["cards"][0]["description"]
                if stored.rstrip("\n") == WANT:
                    break
                s.pg.wait_for_timeout(500)
            rec(f"{tag}: stored note is exactly the expected Markdown", stored.rstrip("\n") == WANT, repr(stored))
    print("RESULT", "PASS" if all(res) else "FAIL", flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", choices=("chromium", "firefox"))
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-kanban-notes-link", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k171d")))
    ok = all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
