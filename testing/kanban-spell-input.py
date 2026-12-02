#!/usr/bin/env python3
"""Kanban spell check with real input: type 'teh wrld colour' in a card title -> teh, wrld underlined;
right-click teh -> pick 'the'; right-click wrld -> Add to Dictionary (kept after reload); Off -> no underlines."""

import argparse
from pathlib import Path
import sys
from uuid import uuid4
import json
import time

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run


def marks(s, field=None):
    got = s.snapshot("home.kanban.spell.marks") or []
    return [m["word"] for m in got if field is None or m["field"] == field]


def spell(s, key):
    return s.snapshot("home.kanban.spell." + key)


def make_board(s, card):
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
    data["columns"][0]["cards"] = [card]
    assert s.pg.request.put(api, data=data, headers={"If-Match": row["version"]}).ok
    return name


def open_card(s, name, loaded=True):
    s.click_text("workspace:switch")
    s.click_text("bar:logo"); time.sleep(1); s.click_text("bar:app:drive")
    assert s.wait_text(f"item:{name}.kanban")
    s.click_text(f"item:{name}.kanban")
    s.key("Return")
    assert s.wait_text("kanban:card:0:0")
    s.click_text("kanban:expand:0:0")
    assert s.wait_text("kanban:card-title")
    if loaded:
        assert s.wait_for(lambda: spell(s, "loaded")), "dictionary did not load"


def check(browser, testn):
    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        name = make_board(s, {"title": "x", "number": None, "description": "", "label": "", "due": "", "checklist": []})
        s.pg.request.delete(s.base + "/api/words/wrld")  # a failed earlier run may have left it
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
        print("  step: Checklist item", flush=True)
        # Checklist item: underline appears.
        s.click_text("kanban:add-checklist")
        s.click_text("kanban:checklist:0")
        s.pg.keyboard.type("buy mlik")
        assert s.wait_for(lambda: marks(s, "checklist:0") == ["mlik"]), marks(s)
        print("  step: Esc with", flush=True)
        # Esc with the menu open closes only the menu.
        s.click_text("kanban:spell:checklist:0:0", button=3)
        assert s.wait_for(lambda: spell(s, "menu")), "no menu"
        s.key("Escape")
        assert s.wait_for(lambda: not spell(s, "menu")), "menu still open"
        assert s.wait_text("kanban:card-title", 3), "Esc closed the card dialog too"
        print("  step: Typing speed", flush=True)
        # Typing speed: 2000 characters into the description.
        s.click_text("kanban:card-description")
        s.key("ctrl+a")
        for label, on in (("spell on", True), ("spell off", False)):
            s.pg.evaluate(f"localStorage.setItem('starsheets.spell', JSON.stringify({{on: {str(on).lower()}, lang: 'en-gb'}}))")
            s.open("drive")
            open_card(s, name, loaded=on)
            s.click_text("kanban:card-description")
            s.key("ctrl+a")
            t0 = time.time()
            s.pg.keyboard.type("hello world " * 17, delay=0)  # 204 chars (CT105 types ~5 chars/s with or without spelling)
            print(f"  {label}: 204 chars typed in {time.time() - t0:.1f}s ({browser})", flush=True)
        s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
        s.open("drive")
        open_card(s, name)
        s.shot(f"{browser}-long")
        print("  step: A second account", flush=True)
        # A second account does not get ada's word.
        assert "wrld" in str(s.pg.request.get(s.base + "/api/words").json()), "ada's word missing from /api/words"
        print("  step: US:", flush=True)
        # US: colour marked.  (Starbase-wide setting, key starsheets.spell.)
        for pref, want in (({"on": True, "lang": "en-us"}, ["colour"]), ({"on": False, "lang": "en-gb"}, None)):
            s.pg.evaluate(f"localStorage.setItem('starsheets.spell', JSON.stringify({json.dumps(pref)}))")
            s.open("drive")
            open_card(s, name, loaded=want is not None)
            if want:
                s.click_text("kanban:card-title")
                s.key("ctrl+a")
                s.pg.keyboard.type("colour color")
                assert s.wait_for(lambda: marks(s, "title") == want), marks(s)
            else:
                s.click_text("kanban:card-description")
                s.pg.keyboard.type(" teh")
                s.pg.wait_for_timeout(2000)
                assert marks(s) == [], marks(s)
        s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
        pass_msg = f"PASS {browser}: underline, suggestion, add to dictionary kept, ignore all, checklist, Esc, bob, US, off"

    # A second account (a separate browser session) does not get ada's word and still sees it marked.
    with Session(browser, testn=testn, theme="light") as b:
        b.sign_in("bob", "bobspassword")
        assert "wrld" not in str(b.pg.request.get(b.base + "/api/words").json()), "bob got ada's word"
        bn = make_board(b, {"title": "wrld", "number": None, "description": "", "label": "", "due": "", "checklist": []})
        open_card(b, bn)
        assert b.wait_for(lambda: marks(b, "title") == ["wrld"]), marks(b)

    with Session(browser, testn=testn, theme="light") as s:
        s.sign_in()
        s.pg.request.delete(s.base + "/api/words/wrld")
    print(pass_msg, flush=True)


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