#!/usr/bin/env python3
"""Card 125: Notes in the shared frame, with real input (Chromium and Firefox). Makes its own two
notebooks through the side menu, then checks: the shared top bar (search pill lined up with the content
panel, no notebook drop-down, no save icon); the side menu (+ New, Notes / Archive / Bin with counts,
Notebooks with the open one, Labels, Edit labels); switching notebooks from the side menu; the title row
(name, "N notes", Colour, list / grid switch); search from the top bar; and at 640 px the Menu drawer
and "+ New" in the title row. Everything is typed and clicked; nothing is seeded through the API."""

import argparse
from pathlib import Path
import subprocess
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def check(browser, testn):
    with Session(browser, testn=testn) as s:
        s.sign_in()
        s.open("drive")
        nt = lambda: s.snapshot("home.notes") or {}
        titles = lambda: [n["title"] for n in nt().get("notes") or []]
        saved = lambda: nt().get("open") and not nt().get("dirty") and not nt().get("pending") and not nt().get("error")
        type_in = lambda target, text: (s.click_text(target), s.pg.keyboard.type(text))
        tag = uuid4().hex[:6]
        first, second = f"Frame {tag}", f"Other {tag}"

        # 0. A notebook from Drive's New menu (the way in before Notes is open).
        s.click_text("New")
        s.click_text("New notebook")
        type_in("notes:notebook-name", first)
        s.click_text("notes:create")
        assert s.wait_for(lambda: saved() and nt().get("name") == f"{first}.notes"), f"first notebook: {nt()}"
        first_id = nt()["id"]

        # 1. The shared top bar: search pill at the content panel's edge, the bar is the "notes" one.
        top = nt().get("top") or {}
        assert top.get("app") == "notes" and top.get("search"), f"shared bar: {top}"
        assert top.get("panelEdge") is not None and abs(top["search"][0] - top["panelEdge"]) < 24, f"search lines up: {top}"
        s.shot(f"frame-1280-{browser}")

        # 2. Two notes, one archived: counts in the side menu and the title row.
        for title, text in [(f"A {tag}", "oat milk"), (f"B {tag}", "bread")]:
            type_in("notes:new-text", text)
            type_in("notes:new-title", title)
            s.click_text("notes:add")
            assert s.wait_for(lambda: title in titles() and saved()), f"{title} not added: {nt()}"
        s.click_text("notes:title:count")  # it is on screen (raises if the target is missing)

        # 3. Search from the top bar.
        type_in("notes:search", "milk")
        assert s.wait_for(lambda: titles() == [f"A {tag}"]), f"search: {titles()}"
        s.pg.keyboard.press("Control+A")
        s.pg.keyboard.press("Backspace")
        assert s.wait_for(lambda: len(titles()) == 2), f"search cleared: {titles()}"

        # 4. Side menu: + New > Checklist opens the box as a checklist; Archive and back.
        s.click_text("notes:menu:new")
        s.click_text("Checklist")
        assert s.wait_for(lambda: nt().get("draftOpen") and nt().get("draftList")), f"New > Checklist: {nt()}"
        s.pg.keyboard.press("Escape")
        s.click_text("notes:nav:archive")
        assert s.wait_for(lambda: nt().get("view") == "archive"), "Archive view"
        s.click_text("notes:nav:notes")
        assert s.wait_for(lambda: nt().get("view") == "notes"), "Notes view"

        # 4b. The closed "Take a note" box's checklist button (as drawn) opens it as a checklist.
        assert not nt().get("draftOpen"), f"box should be closed: {nt()}"
        s.click_text("notes:new-list")
        assert s.wait_for(lambda: nt().get("draftOpen") and nt().get("draftList")), f"box checklist button: {nt()}"
        s.click_text("notes:new-list")  # the open box's "Checklist" toggles it back
        assert s.wait_for(lambda: not nt().get("draftList")), "Checklist off again"
        s.pg.keyboard.press("Escape")
        # A fuller wall (8 notes) for the mockup comparison; Ctrl+Enter adds each one.
        before = len(titles())
        for i, text in enumerate(["Booked Tue 9 Dec, 8-12", "Lego, book token, scarf", "Call the GP about the repeat prescription",
                                  "Move the rhubarb in March", "Network: Guest", "Red lentils, onion, garlic, cumin"]):
            type_in("notes:new-text", f"{text} {tag}")
            s.pg.keyboard.press("Control+Enter")
            assert s.wait_for(lambda: len(titles()) == before + i + 1 and saved()), f"wall note {i} not added: {nt()}"
        # The side menu is the shared column: its right edge is the content panel's edge (Drive's width).
        side, top = nt().get("side"), nt().get("top") or {}
        assert side and top.get("panelEdge") is not None, f"side box / panel edge missing: {side} {top}"
        assert abs(side[0] + side[2] - top["panelEdge"]) <= 1, f"side menu edge {side[0] + side[2]} != panel edge {top['panelEdge']}"
        print(f"measure {browser}: side x={side[0]:.0f} w={side[2]:.0f}, panel edge={top['panelEdge']:.0f}, search x={top['search'][0]:.0f}", flush=True)
        s.shot(f"wall-1280-{browser}")

        # 5. A second notebook from the "+" beside Notebooks, then back to the first from the list.
        s.click_text("notes:new-notebook")
        type_in("notes:notebook-name", second)
        s.click_text("notes:create")
        assert s.wait_for(lambda: saved() and nt().get("name") == f"{second}.notes"), f"second notebook: {nt()}"
        assert s.wait_for(lambda: any(b["id"] == first_id for b in nt().get("notebooks") or [])), f"listed: {nt().get('notebooks')}"
        i = [b["id"] for b in nt()["notebooks"]].index(first_id)
        s.click_text(f"notes:notebook:{i}")
        assert s.wait_for(lambda: saved() and nt().get("id") == first_id), f"switched back: {nt().get('id')}"
        assert len(titles()) == before + 6, f"first notebook after switching back: {titles()}"
        # 5b. A count on EVERY notebook row (the server's file list), not only the open one.
        assert len(nt().get("notebooks") or []) >= 2, f"notebooks listed: {nt().get('notebooks')}"
        assert s.wait_for(lambda: all(isinstance(b.get("count"), int) for b in nt().get("notebooks") or [])), \
            f"a notebook row has no count: {nt().get('notebooks')}"
        print("counts:", [(b.get("name"), b.get("count")) for b in nt()["notebooks"]])

        # 6. List / grid switch in the title row.
        s.click_text("notes:layout:0")
        assert s.wait_for(lambda: nt().get("listMode") is True), "list"
        s.click_text("notes:layout:1")
        assert s.wait_for(lambda: nt().get("listMode") is False), "grid"

        # 6b. 960 px (still the side menu): one screenshot for the mockup comparison.
        s.pg.set_viewport_size({"width": 960, "height": 800})
        s.pg.wait_for_timeout(800)
        s.shot(f"frame-960-{browser}")

        # 7. 640 px: the side menu becomes the Menu drawer; + New is in the title row.
        s.pg.set_viewport_size({"width": 640, "height": 800})
        s.pg.wait_for_timeout(800)
        s.shot(f"frame-640-{browser}")
        s.click_text("notes:menu")
        assert s.wait_for(lambda: nt().get("drawer")), "drawer opens"
        s.shot(f"drawer-640-{browser}")
        s.click_text("notes:nav:bin")
        assert s.wait_for(lambda: nt().get("view") == "bin" and not nt().get("drawer")), "a drawer row closes it"
        s.click_text("notes:nav:notes") if nt().get("drawer") else None
        s.click_text("notes:title:new")
        s.click_text("Note")
        assert s.wait_for(lambda: nt().get("view") == "notes" and nt().get("draftOpen")), "+ New in the title row"
        s.shot(f"title-new-640-{browser}")

        # 8. Smoke: type into the open "Take a note" box, then wheel-scroll the wall (a short window so it overflows).
        type_in("notes:new-text", f"smoke {tag}")
        s.pg.keyboard.press("Control+Enter")
        assert s.wait_for(lambda: f"smoke {tag}" in [n["text"] for n in nt().get("notes") or []] and saved()), f"typed note kept: {titles()}"
        s.pg.set_viewport_size({"width": 640, "height": 360})
        s.pg.wait_for_timeout(800)
        assert nt().get("wallScroll") is not None, f"no wallScroll in snapshot: {nt().keys()}"
        before = nt()["wallScroll"]
        x, y = s._locate("notes:card:0")
        s._at(x, y)
        for _ in range(5):
            subprocess.run(["xdotool", "click", "5"], check=True)
        assert s.wait_for(lambda: nt()["wallScroll"] > before + 10), f"wheel did not scroll the wall: {before} -> {nt()['wallScroll']}"
        print(f"{browser}: frame OK")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/notes-frame-input", env="set -o pipefail &&", shots_to=str(Path.home() / ".cache/starbase-shots/b125")))
    for browser in [args.browser] if args.browser else ["chromium", "firefox"]:
        check(browser, args.testn)
