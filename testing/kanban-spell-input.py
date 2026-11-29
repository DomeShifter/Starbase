#!/usr/bin/env python3
"""Kanban spell check with real input: type 'teh wrld colour' in a card title -> teh, wrld underlined;
right-click teh -> pick 'the'; right-click wrld -> Add to Dictionary (kept after reload); Off -> no underlines."""

import argparse
from pathlib import Path
import sys
from uuid import uuid4

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def marks(s, field=None):
    got = s.snapshot("home.kanban.spell.marks") or []
    return [m["word"] for m in got if field is None or m["field"] == field]


def spell(s, key):
    return s.snapshot("home.kanban.spell." + key)


def open_card(s, name):
    s.click_text("workspace:switch")
    s.click_text("workspace:drive")
    assert s.wait_text(f"item:{name}.kanban")
    s.click_text(f"item:{name}.kanban")
    s.key("Return")
    assert s.wait_text("kanban:card:0:0")
    s.click_text("kanban:expand:0:0")
    assert s.wait_text("kanban:card-title")
    assert s.wait_for(lambda: spell(s, "loaded")), "dictionary did not load"


def check(browser, testn):
    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        s.open("drive")
        name = f"Spell {uuid4().hex[:6]}"
        s.click_text("New")
        s.click_text("New Kanban board")
        s.click_text("kanban:board-name")
        s.pg.keyboard.type(name)
        s.click_text("kanban:create")
        assert s.wait_text("kanban:save:saved")
        root = s.base + "/api/files"
        row = next(r for r in s.pg.request.get(root).json()["files"] if r["name"] == name + ".kanban")
        api = root + "/" + row["id"]
        data = s.pg.request.get(api).json()
        data["columns"][0]["cards"] = [{"title": "x", "number": None, "description": "", "label": "", "due": "", "checklist": []}]
        assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
        open_card(s, name)
        # Type with the real keyboard into the title.
        s.click_text("kanban:card-title")
        s.key("ctrl+a")
        s.pg.keyboard.type("teh wrld colour")
        assert s.wait_for(lambda: marks(s, "title") == ["teh", "wrld"]), marks(s)
        s.shot(f"{browser}-underlined")
        # Right-click teh -> suggestions include 'the'; pick it.
        s.click_text("kanban:spell:title:0", button=3)
        assert s.wait_for(lambda: spell(s, "menu")), "no menu"
        sug = spell(s, "menu")["suggestions"]
        assert "the" in sug, sug
        s.shot(f"{browser}-menu")
        s.click_text(f"kanban:spell:suggest:{sug.index('the')}")
        assert s.wait_for(lambda: marks(s, "title") == ["wrld"]), marks(s)
        # Add wrld to the dictionary: underline gone, and kept after a reload.
        s.click_text("kanban:spell:title:0", button=3)
        assert s.wait_for(lambda: spell(s, "menu"))
        s.click_text("kanban:spell:add")
        assert s.wait_for(lambda: marks(s, "title") == []), marks(s)
        assert "wrld" in spell(s, "words")
        s.click_text("kanban:apply-card")
        assert s.wait_text("kanban:save:saved")
        s.open("drive")
        open_card(s, name)
        assert s.wait_for(lambda: "wrld" in (spell(s, "words") or [])), "word not on the account after reload"
        s.click_text("kanban:card-description")
        s.pg.keyboard.type("wrld teh")
        assert s.wait_for(lambda: marks(s, "description") == ["teh"]), marks(s)
        # Ignore All: the mark goes.
        s.click_text("kanban:spell:description:0", button=3)
        assert s.wait_for(lambda: spell(s, "menu"))
        s.click_text("kanban:spell:ignore-all")
        assert s.wait_for(lambda: marks(s, "description") == []), marks(s)
        # Off (the Starbase-wide setting, key starsheets.spell): no underlines.
        s.pg.evaluate("localStorage.setItem('starsheets.spell', JSON.stringify({on: false, lang: 'en-gb'}))")
        s.open("drive")
        open_card(s, name)
        s.click_text("kanban:card-description")
        s.pg.keyboard.type(" teh")
        s.pg.wait_for_timeout(2000)
        assert marks(s) == [], marks(s)
        s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
        s.pg.request.delete(s.base + "/api/words/wrld")
        print(f"PASS {browser}: underline, suggestion, add to dictionary kept, ignore all, off", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--testn", type=int, required=True)
    parser.add_argument("--browser", choices=("chromium", "firefox"))
    parser.add_argument("--remote", action="store_true")
    args = parser.parse_args()
    if not args.remote:
        sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/kanban-spell-input", env="set -o pipefail &&",
                              shots_to=str(Path.home() / ".cache/starbase-shots/kbs")))
    for browser in (args.browser,) if args.browser else ("chromium", "firefox"):
        check(browser, args.testn)
