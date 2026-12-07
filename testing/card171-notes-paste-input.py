#!/usr/bin/env python3
"""Card 171 slice 5 (list E: the browser's clipboard): rich paste in a Kanban card's notes.

Real input (Chromium): HTML is put on the clipboard by a real Ctrl+C on a formatted page element, then Ctrl+V in the
notes box gives formatted text (heading + bold, stored as Markdown); Ctrl+Shift+V pastes only the plain text.
(The conversion rules themselves: unit tests in crates/design/src/note/html_tests.rs; the editor: kittest.)

Run: sb-run-script testing/card171-notes-paste-input.py --testn <n> --up   (SLOT=<slot>)
"""
import argparse
import os
import sys
from pathlib import Path
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
import starbase_ui as U
from starbase_ui import Session, ship_and_run

NEEDS = {"binds": [], "seed": None, "features": [], "users": ["ada"]}
MOD = "Control"
HTML = "<h2>Pasted title</h2><p>some <b>bold</b> words</p>"


def dig(d, path):
    for k in path.split("."):
        d = d.get(k) if isinstance(d, dict) else None
    return d


def run(br, testn):
    res = []

    def rec(n, ok, d=""):
        res.append(bool(ok))
        print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True)

    name = f"Paste {uuid4().hex[:6]}"
    with Session(br, testn=testn, outdir="shots") as s:
        with s.setup():
            s.sign_in("ada")
            root = s.base + "/api/files"
            s.open("drive")
            s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
            s.pg.keyboard.type(name); s.click_text("kanban:create")
            s.need(s.wait_text("kanban:save:saved"), "board created")
            row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
            api = root + "/" + row["id"]
            data = s.pg.request.get(api).json()
            data["columns"][0]["cards"] = [{"title": "Paste me", "number": None, "description": "", "label": "", "due": "", "checklist": []}]
            s.need(s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok, "card seeded")
            s.pg.goto(s.base + f"/?board={row['id']}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            s.need(s.wait_text("kanban:card:0:0", secs=60), "board open")
            s.click_text("kanban:expand:0:0")
            s.need(s.wait_text("kanban:card-description"), "notes box shows")
            # A formatted element on the page, copied with a real Ctrl+C (works on plain http too).
            s.pg.evaluate("""(h) => { const d = document.createElement('div'); d.id = 'c171src'; d.contentEditable = 'true';
              d.style.cssText = 'position:fixed;left:0;top:0;width:10px;height:10px;opacity:0.01;z-index:99999'; d.innerHTML = h;
              document.body.appendChild(d); d.focus(); const r = document.createRange(); r.selectNodeContents(d);
              const g = getSelection(); g.removeAllRanges(); g.addRange(r); }""", HTML)
            s.pg.keyboard.press(f"{MOD}+c")
            s.pg.wait_for_timeout(300)
            s.pg.evaluate("() => document.getElementById('c171src').remove()")
            box = dig(s.snapshot() or {}, "home.kanban.cardWindow.notes")
            s.need(box, "notes box rect")
            s.pg.mouse.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
            s.pg.wait_for_timeout(400)
            s.need((dig(s.snapshot() or {}, "home.kanban.richNote") or {}).get("focused"), "notes box focused")

        def stored():
            for _ in range(20):
                d = s.pg.request.get(api).json()["columns"][0]["cards"][0]["description"]
                if d.strip():
                    return d
                s.pg.wait_for_timeout(500)
            return d

        s.pg.keyboard.press(f"{MOD}+v")
        s.pg.wait_for_timeout(1500)
        got = stored()
        for _ in range(10):
            if "**bold**" in got:
                break
            s.pg.wait_for_timeout(500)
            got = stored()
        rec("Ctrl+V gives a heading and bold text", "## Pasted title" in got and "some **bold** words" in got, repr(got))
        s.shot(f"c171-paste-{br}")
        s.pg.keyboard.press(f"{MOD}+Shift+v")
        s.pg.wait_for_timeout(2000)
        got2 = ""
        for _ in range(12):
            got2 = s.pg.request.get(api).json()["columns"][0]["cards"][0]["description"]
            if got2 != got:
                break
            s.pg.wait_for_timeout(500)
        added = got2[len(got):] if got2.startswith(got) else got2
        rec("Ctrl+Shift+V pastes plain text only", got2 != got and "**" not in added and "##" not in added and "some bold words" in got2, repr(got2))
        print(f"SBK browser: {br}", flush=True)
    return all(res)


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-c171-paste", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k171e")))
    ok = run("chromium", a.testn)
    print("RESULT", "PASS" if ok else "FAIL", flush=True)
    sys.exit(0 if ok else 1)
