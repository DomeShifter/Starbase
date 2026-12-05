#!/usr/bin/env python3
"""Real input for card 171 slice 3: the notes toolbar, shortcuts, lists and ticks (switch ?notes=rich).
Run: python3 testing/kanban-notes-format-input.py --testn N [--browser chromium|firefox]
ada seeds a board with one card whose note is "Budget 2400", opens it with ?notes=rich and, with real
keys and clicks: selects "2400" and makes it bold with the toolbar; Ctrl+I / Ctrl+B / Strikethrough toggle
on and off (Firefox's own Ctrl+B / Ctrl+I must not take the key); the text style menu sets Heading 1,
Heading 2 and Normal text; "- " starts a bulleted list and Ctrl+Z gives the typed "- " back; Tab / Shift+Tab
indent and outdent; Enter on an empty item ends the list; "1. " starts a numbered list; Ctrl+Shift+8 / 7
and the bullets / numbers buttons switch the list kind; "[] " starts a tick list, Ctrl+Shift+9 and the
ticks button toggle it; Clear formatting and Ctrl+Z; a click on a tick flips it; Done, then the stored
note is checked exactly and a reopen still shows the tick done. Without the switch the old box is unchanged.
Smoke: wheel over the box. Light and dark, 1280x800 and 640x480 (buttons in the More menu there).
Shots in ~/.cache/starbase-shots/k171c (compare with card171-mock r2-4-toolbar-*).
Keep at merge: yes (slice 4 adds links)."""
import argparse
import os
import sys
from uuid import uuid4

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

MOD = "Meta" if sys.platform == "darwin" else "Control"
WANT = "Budget **2400**\n## Plan\n- alpha\n- beta\n1. one\n- [x] Call"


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

    name = f"Fmt {uuid4().hex[:6]}"
    fid = None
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
                data["columns"][0]["cards"] = [{"title": "Format me", "number": None, "description": "Budget 2400", "label": "", "due": "", "checklist": []}]
                ok = s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
                return row["id"], api, ok

            def key(k, wait=250):
                s.pg.keyboard.press(k)
                s.pg.wait_for_timeout(wait)
                return rich(s)

            def typed(t, wait=300):
                s.pg.keyboard.type(t)
                s.pg.wait_for_timeout(wait)
                return rich(s)

            def tool(n, wait=300):
                """Click a toolbar button; on a narrow window it may sit in the More menu."""
                t = f"kanban:note-tool:{n}"
                if not s.wait_text(t, secs=1):
                    s.click_text("kanban:note-tool:more")
                    s.wait_text(t, secs=5)
                s.click_text(t)
                s.pg.wait_for_timeout(wait)
                return rich(s)

            def style(label):
                s.click_text("kanban:note-tool:style")
                s.wait_text(f"kanban:note-tool:style:{label}", secs=5)
                s.click_text(f"kanban:note-tool:style:{label}")
                s.pg.wait_for_timeout(300)
                return rich(s)

            for w, h in ((1280, 800), (640, 480)):
                fid, api, ok = seed()
                tag = f"{theme} {w}"
                rec(f"{tag}: card seeded", ok)
                s.pg.set_viewport_size({"width": w, "height": h})
                s.pg.goto(s.base + f"/?board={fid}&test&notes=rich", wait_until="commit")
                s.pg.wait_for_function("window.starsheets", timeout=180000)
                assert s.wait_text("kanban:card:0:0", secs=60), "board did not open"
                s.click_text("kanban:expand:0:0")
                rec(f"{tag}: notes box shows", s.wait_text("kanban:card-description"))
                rec(f"{tag}: toolbar shows", s.wait_text("kanban:note-tool:bold", secs=10) and s.wait_text("kanban:note-tool:style", secs=2))
                box = dig(s.snapshot() or {}, "home.kanban.cardWindow.notes")
                s.pg.mouse.click(box[0] + box[2] - 20, box[1] + box[3] - 20)
                s.pg.wait_for_timeout(300)
                r = rich(s)
                rec(f"{tag}: click puts the caret at the end", r.get("focused") and r.get("caret") == [0, 11], r.get("caret"))
                for _ in range(4):
                    s.pg.keyboard.press("Shift+ArrowLeft")
                r = tool("bold")
                rec(f"{tag}: Bold button makes the selection bold", r.get("bold") and r.get("anchor") != r.get("caret"), (r.get("bold"), r.get("anchor"), r.get("caret")))
                s.shot(f"c171c-{br}-{theme}-{w}-bold")
                r = key(f"{MOD}+i")
                rec(f"{tag}: Ctrl+I makes it italic", r.get("italic"), r.get("italic"))
                r = key(f"{MOD}+i")
                rec(f"{tag}: Ctrl+I again takes italic off", not r.get("italic") and r.get("plain") == "Budget 2400", r.get("plain"))
                r = key(f"{MOD}+b")
                rec(f"{tag}: Ctrl+B takes bold off", not r.get("bold"))
                r = key(f"{MOD}+b")
                rec(f"{tag}: Ctrl+B puts bold back", r.get("bold"))
                r = tool("strike")
                rec(f"{tag}: Strikethrough on", r.get("strike"))
                r = tool("strike")
                rec(f"{tag}: Strikethrough off", not r.get("strike") and r.get("bold"))
                # Headings from the text style menu.
                key("End")
                key("Enter")
                typed("Plan")
                r = style("heading-1")
                rec(f"{tag}: style menu Heading 1", r.get("para") == "Heading(1)", r.get("para"))
                r = style("normal-text")
                rec(f"{tag}: style menu Normal text", r.get("para") == "Normal", r.get("para"))
                r = style("heading-2")
                rec(f"{tag}: style menu Heading 2", r.get("para") == "Heading(2)", r.get("para"))
                # "- " starts a list; Ctrl+Z gives the typed characters back.
                key("Enter")
                r = typed("- ")
                rec(f"{tag}: '- ' starts a bulleted list", r.get("para") == "Bullet", r.get("para"))
                r = key(f"{MOD}+z")
                rec(f"{tag}: Ctrl+Z gives the typed '- ' back", r.get("para") == "Normal" and (r.get("plain") or "").endswith("Plan\n- "), (r.get("para"), (r.get("plain") or "")[-10:]))
                key("Backspace"); key("Backspace")
                r = typed("- alpha")
                rec(f"{tag}: typed '- alpha' is a bullet", r.get("para") == "Bullet" and (r.get("plain") or "").endswith("Plan\nalpha"), (r.get("plain") or "")[-12:])
                key("Enter")
                typed("beta")
                b0 = rich(s).get("plain")
                r = key("Tab")
                rec(f"{tag}: Tab indents the item (text unchanged, caret kept)", r.get("plain") == b0 and r.get("para") == "Bullet" and r.get("focused"), r.get("caret"))
                r = key("Shift+Tab")
                rec(f"{tag}: Shift+Tab outdents it", r.get("plain") == b0 and r.get("para") == "Bullet")
                key("Enter")
                r = key("Enter")
                rec(f"{tag}: Enter on an empty item ends the list", r.get("para") == "Normal", r.get("para"))
                r = typed("1. one")
                rec(f"{tag}: '1. ' starts a numbered list", r.get("para") == "Numbered", r.get("para"))
                r = key(f"{MOD}+Shift+8")
                rec(f"{tag}: Ctrl+Shift+8 makes it bulleted", r.get("para") == "Bullet", r.get("para"))
                r = key(f"{MOD}+Shift+7")
                rec(f"{tag}: Ctrl+Shift+7 makes it numbered", r.get("para") == "Numbered", r.get("para"))
                r = tool("bullets")
                rec(f"{tag}: bullets button", r.get("para") == "Bullet", r.get("para"))
                r = tool("numbers")
                rec(f"{tag}: numbers button", r.get("para") == "Numbered", r.get("para"))
                r = tool("numbers")
                rec(f"{tag}: numbers button again ends the list", r.get("para") == "Normal", r.get("para"))
                r = tool("numbers")
                rec(f"{tag}: numbers button once more", r.get("para") == "Numbered", r.get("para"))
                key("End")
                key("Enter")
                key("Enter")
                r = typed("[] Call")
                rec(f"{tag}: '[] ' starts a tick list", r.get("para") == "Tick" and [x for x in r.get("ticks", []) if not x[1]], (r.get("para"), r.get("ticks")))
                r = key(f"{MOD}+Shift+9")
                rec(f"{tag}: Ctrl+Shift+9 takes the tick off", r.get("para") == "Normal", r.get("para"))
                r = key(f"{MOD}+Shift+9")
                rec(f"{tag}: Ctrl+Shift+9 puts it back", r.get("para") == "Tick", r.get("para"))
                r = tool("ticks")
                rec(f"{tag}: ticks button off", r.get("para") == "Normal", r.get("para"))
                r = tool("ticks")
                rec(f"{tag}: ticks button on", r.get("para") == "Tick", r.get("para"))
                key("Shift+Home")
                r = tool("clear")
                rec(f"{tag}: Clear formatting makes it plain", r.get("para") == "Normal", r.get("para"))
                r = key(f"{MOD}+z")
                rec(f"{tag}: Ctrl+Z brings the tick back", r.get("para") == "Tick", r.get("para"))
                s.shot(f"c171c-{br}-{theme}-{w}-lists")
                ticks = r.get("ticks") or []
                if ticks:
                    s.click_text(f"kanban:note-tick:{len(ticks) - 1}")
                    s.pg.wait_for_timeout(400)
                r = rich(s)
                rec(f"{tag}: a click on the tick ticks it", any(x[1] for x in r.get("ticks", [])), r.get("ticks"))
                final = r.get("plain")
                s.pg.mouse.move(box[0] + box[2] / 2, box[1] + box[3] / 2)
                s.pg.mouse.wheel(0, 300)
                s.pg.wait_for_timeout(300)
                rec(f"{tag}: wheel changes no text", rich(s).get("plain") == final)
                s.click_text("kanban:save-card")
                rec(f"{tag}: Done returns to the board", s.wait_text("kanban:card:0:0", secs=20))
                stored = ""
                for _ in range(20):
                    stored = s.pg.request.get(api).json()["columns"][0]["cards"][0]["description"]
                    if stored.rstrip("\n") == WANT:
                        break
                    s.pg.wait_for_timeout(500)
                rec(f"{tag}: stored note is exactly the expected Markdown", stored.rstrip("\n") == WANT, repr(stored))
                s.click_text("kanban:expand:0:0")
                s.wait_text("kanban:card-description")
                s.pg.wait_for_timeout(500)
                again = rich(s)
                rec(f"{tag}: reopened, the tick is still done", any(x[1] for x in again.get("ticks", [])) and again.get("plain") == final, again.get("ticks"))
                s.shot(f"c171c-{br}-{theme}-{w}-reopened")
                s.click_text("kanban:card-close")
                s.wait_text("kanban:card:0:0", secs=20)
            # Switch off: the old notes box, no toolbar, no rich editor.
            s.pg.set_viewport_size({"width": 1280, "height": 800})
            s.pg.goto(s.base + f"/?board={fid}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            assert s.wait_text("kanban:card:0:0", secs=60)
            s.click_text("kanban:expand:0:0")
            rec(f"{theme}: switch off shows the notes box", s.wait_text("kanban:card-description"))
            rec(f"{theme}: switch off has no rich editor or toolbar", dig(s.snapshot() or {}, "home.kanban.richNote") is None and not s.wait_text("kanban:note-tool:bold", secs=1))
            desc0 = dig(s.snapshot() or {}, "home.kanban.cardEdit.description") or ""
            s.click_text("kanban:card-description")
            s.pg.keyboard.type("x")
            s.pg.wait_for_timeout(300)
            desc = dig(s.snapshot() or {}, "home.kanban.cardEdit.description") or ""
            rec(f"{theme}: switch off, the old box still takes typing", len(desc) == len(desc0) + 1, desc[-20:])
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
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-kanban-notes-format", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k171c")))
    ok = all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
