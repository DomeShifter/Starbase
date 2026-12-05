#!/usr/bin/env python3
"""Real input for card 268: a view-only Kanban card offers no checklist add/remove (ada, the board owner, still does).
Built from kanban-notes-input.py (card 171 slice 1): bob reads the notes as a page.
Run: python3 testing/kanban-notes-input.py --testn N [--browser chromium|firefox]
ada seeds a board (headings, bullets, numbers, ticks, a link), shares it view-only with bob. bob opens the card:
no marks (# or *) on screen, the link is clickable and opens, text >= 12 px, wheel-scroll and typing change nothing.
Light and dark, 1280 and 640. Shots in ./shots (compare with card171-mock r2-2 / r2-6).
Keep at merge: no (one-off; the kanban unit test viewer_card_offers_no_checklist_editing is the lasting check)."""
import argparse
import os
import sys
from uuid import uuid4

sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
from starbase_ui import Session, ship_and_run  # noqa: E402

NOTE = ("# Plan\n\nSome **bold** words and a [site link](https://example.com/page) here.\n\n- first bullet\n- second bullet\n\n"
        "1. step one\n2. step two\n\n- [x] done thing\n- [ ] open thing\n")


def check(br, testn):
    res = []
    def rec(n, ok, d=""):
        res.append(bool(ok)); print(("PASS " if ok else "FAIL ") + f"{br}: {n}", d, flush=True)
    name = f"Notes {uuid4().hex[:6]}"
    for theme in ("light", "dark"):
        if theme == "light":
            with Session(br, testn=testn, theme="light") as s:
                s.sign_in("ada"); s.open("drive")
                s.click_text("New"); s.click_text("New Kanban board"); s.click_text("kanban:board-name")
                s.pg.keyboard.type(name); s.click_text("kanban:create")
                assert s.wait_text("kanban:save:saved")
                root = s.base + "/api/files"
                row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
                api = root + "/" + row["id"]
                data = s.pg.request.get(api).json()
                data["columns"][0]["cards"] = [{"title": "Read me", "number": None, "description": NOTE, "label": "", "due": "", "checklist": [[False, "Pay the printer"], [True, "Collect badges"]]}]
                rec("ada saves the note", s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok)
                r = s.pg.request.post(api + "/sharing", data={"people": {"bob": "view"}})
                rec("ada shares view-only with bob", r.ok, r.status)
        with Session(br, testn=testn, theme=theme) as s:
            s.sign_in("bob"); s.open("drive", tab="shared")
            assert s.wait_text(f"item:{name}.kanban"), "bob does not see the shared board"
            s.pg.goto(s.base + f"/?board={row['id']}&test", wait_until="commit")
            s.pg.wait_for_function("window.starsheets", timeout=180000)
            for w, h in ((1280, 800), (640, 480)):
                s.pg.set_viewport_size({"width": w, "height": h}); s.pg.wait_for_timeout(800)
                if not s.wait_text("kanban:card:0:0", secs=40):
                    sn = s.snapshot() or {}
                    print("DEBUG", s.pg.url, [k for k in (sn.get("targets") or {}) if "kanban" in k][:20], str((sn.get("home") or {}).get("kanban"))[:500], flush=True)
                    raise AssertionError("shared board did not open to its card")
                s.click_text("kanban:expand:0:0")
                rec(f"{theme} {w}: viewer sees the notes page", s.wait_text("kanban:card-description"))
                rec(f"{theme} {w}: View only chip", s.wait_text("kanban:view-only"))
                snap = s.snapshot() or {}
                links = dig(snap, "home.kanban.notePage.links") or []
                rec(f"{theme} {w}: one link found", len(links) >= 1, links)
                tg = snap.get("targets") or {}
                sz = (snap.get("target_sizes") or {}).get("kanban:note-link:0")
                rec(f"{theme} {w}: link text >= 12 px", bool(sz) and sz[1] >= 12, sz)
                rec(f"{theme} {w}: viewer: no add-checklist button", "kanban:add-checklist" not in tg, [k for k in tg if "checklist" in k])
                rec(f"{theme} {w}: viewer: no remove buttons", not any(k.startswith("kanban:checklist-remove") for k in tg))
                rec(f"{theme} {w}: viewer: checklist items still shown", "kanban:checklist:0" in tg and "kanban:checklist:1" in tg)
                s.shot(f"c268-{br}-{theme}-{w}")
                s.pg.mouse.move(*tg["kanban:card-description"]); s.pg.mouse.wheel(0, 300); s.pg.keyboard.type("zzz")
                s.pg.wait_for_timeout(500)
                rec(f"{theme} {w}: typing changed nothing", not (dig(s.snapshot() or {}, "home.kanban.editor") or {}).get("dirty"))
                if w == 1280:
                    with s.pg.context.expect_page(timeout=8000) as pop:
                        s.click_text("kanban:note-link:0")
                    p = pop.value
                    rec(f"{theme}: link opens a new tab", "example.com" in p.url, p.url)
                    p.close(); s.pg.bring_to_front()
                    rec(f"{theme}: opened recorded", dig(s.snapshot() or {}, "home.kanban.notePage.opened"))
                s.click_text("kanban:viewer-close")
                rec(f"{theme} {w}: Close returns to the board", s.wait_text("kanban:card:0:0"))
        if theme == "dark":
            with Session(br, testn=testn, theme="dark") as s:
                s.sign_in("ada"); s.pg.goto(s.base + f"/?board={row['id']}&test", wait_until="commit")
                s.pg.wait_for_function("window.starsheets", timeout=180000)
                s.pg.set_viewport_size({"width": 1280, "height": 800})
                assert s.wait_text("kanban:card:0:0", secs=40), "ada's board did not open"
                s.click_text("kanban:expand:0:0")
                rec("owner: add-checklist button shown", s.wait_text("kanban:add-checklist"))
                tg = (s.snapshot() or {}).get("targets") or {}
                rec("owner: remove buttons shown", "kanban:checklist-remove:0" in tg)
                s.shot(f"c268-{br}-owner-dark-1280")
    print("RESULT", "PASS" if all(res) else "FAIL", flush=True)
    return all(res)


def dig(d, path):
    for k in path.split("."):
        d = d.get(k) if isinstance(d, dict) else None
    return d


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--testn", type=int, required=True)
    ap.add_argument("--browser", choices=("chromium", "firefox"))
    ap.add_argument("--remote", action="store_true")
    a = ap.parse_args()
    if not a.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/starbase-kanban-viewer", env="set -o pipefail &&", shots_to=os.path.expanduser("~/.cache/starbase-shots/k268")))
    ok = all([check(b, a.testn) for b in ((a.browser,) if a.browser else ("chromium", "firefox"))])
    sys.exit(0 if ok else 1)
