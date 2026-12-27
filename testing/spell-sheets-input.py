#!/usr/bin/env python3
"""Real-input check of Sheets spell check + Settings > Spelling (Chromium and Firefox).

Run against an isolated Starbase test server:  python3 testing/spell-sheets-input.py --testn <n>
Needs accounts ada and bob (the test server's seed users). Reads the hook's `spell` state
(on, lang, loaded, source, words, marked = words underlined in the cell being typed).
"""
import argparse
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path.home() / ".claude/tools"))
from starbase_ui import Session, ship_and_run

CELL = (400, 330)


def type_in_cell(s, text):
    """Real typing into the first cell; leaves the cell in edit mode."""
    s.click_xy(*CELL)
    s.key("Delete")
    s.key("F2")
    subprocess.run(["xdotool", "type", "--delay", "40", text], check=True)
    time.sleep(0.6)


def click_word(s, word):
    """Clicks the word at the start of the cell being edited, wherever the app says that cell is."""
    x, y = s.snapshot("activeXY")  # the middle of the active cell
    s.click_xy(x - 18, y)
    assert marked(s) == [word], (s.snapshot("cell"), marked(s))


def marked(s):
    return s.snapshot("spell.marked")


def waitfor(s, fn, what, secs=15):
    assert s.wait_for(fn, secs=secs), f"{what}: {s.snapshot('spell')}"


def stop_edit(s):
    s.key("Escape")


def settings(s, tab="Spelling"):
    s.click_xy(71, 44)  # File menu (DOM menu bar)
    time.sleep(0.5)
    s.click_text("Settings")
    s.click_text(f"settings:section:{tab.lower()}")
    waitfor(s, lambda: s.snapshot("targets.spell:on") is not None, "Spelling tab shown")


def press(s, name):
    """Clicks something of the Spelling section, turned into view inside the pane of the window first."""
    x, y = s.snapshot("targets")["settings:scroll"]  # the middle of the pane; it is 440 high in this window
    s.click_text(name, clip=(x - 330, y - 215, x + 330, y + 215))


def close_settings(s):
    s.click_text("Cancel")


def check(browser, testn):
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("ada")
        # A browser list from before, without an account's name on it: left as it is (card 632).
        s.open("sheets")
        # Re-runnable: start from an empty word list (earlier runs leave words on the account).
        s.pg.evaluate("fetch('/api/words').then(r=>r.json()).then(j=>Promise.all((j.words||[]).map(w=>fetch('/api/words/'+encodeURIComponent(w),{method:'DELETE'}))))")
        s.pg.evaluate("localStorage.setItem('starsheets_words','zebrafishx\\nkanbanx')")
        s.pg.evaluate("localStorage.removeItem('starsheets.spell')")
        s.open("sheets")

        # 1. UK default: colour fine, wrld marked, London not marked in a cell.
        type_in_cell(s, "colour wrld London")
        waitfor(s, lambda: s.snapshot("spell.loaded") == "en-GB" and s.snapshot("spell.source") == "Server", "UK dictionary + words loaded")
        waitfor(s, lambda: marked(s) == ["wrld"], "only wrld marked (colour right in UK, London skipped)")
        # 8. The list without a name stays in the browser and is not taken for the account's.
        assert not {"zebrafishx", "kanbanx"} & set(s.snapshot("spell.words")), s.snapshot("spell.words")
        assert s.pg.evaluate("localStorage.getItem('starsheets_words')") == "zebrafishx\nkanbanx"

        # 4. Suggestion: click the marked word, pick "world"; then Add to dictionary for another word.
        stop_edit(s)
        s.key("Escape")
        # Pick a suggestion: the cell text must change to the chosen word.
        type_in_cell(s, "wrld")
        click_word(s, "wrld")
        time.sleep(0.5)
        s.shot("underline-menu")
        s.click_text("world")
        s.key("Return")
        s.key("Up")
        waitfor(s, lambda: s.snapshot("cell.input") == "world", "suggestion replaced the cell text")
        s.key("Escape")
        # Add to dictionary through the menu (click on the word in the cell being edited).
        type_in_cell(s, "wrld")
        click_word(s, "wrld")
        time.sleep(0.5)
        s.click_text("Add “wrld” to dictionary")
        waitfor(s, lambda: "wrld" in (s.snapshot("spell.words") or []), "wrld added to the account")
        waitfor(s, lambda: marked(s) == [], "wrld no longer marked")
        stop_edit(s)

        # 5. Kept after a reload.
        s.open("sheets")
        waitfor(s, lambda: s.snapshot("spell.source") in ("Server", "Unasked", "Loading"), "reloaded")
        type_in_cell(s, "wrld")
        waitfor(s, lambda: s.snapshot("spell.source") == "Server" and "wrld" in s.snapshot("spell.words"), "word kept after reload")
        assert marked(s) == [], marked(s)
        stop_edit(s)

        # 3. Settings: US switch marks "colour"; UK back; add/remove/import; off = no underlines.
        settings(s)
        s.shot("spelling-tab")
        press(s, "select:spell_lang")
        s.click_text("select:spell_lang:American English (US)")
        waitfor(s, lambda: s.snapshot("spell.lang") == "en-US", "US chosen")
        close_settings(s)
        type_in_cell(s, "colour")
        waitfor(s, lambda: s.snapshot("spell.loaded") == "en-US" and marked(s) == ["colour"], "US marks colour")
        stop_edit(s)

        settings(s)
        press(s, "select:spell_lang")
        s.click_text("select:spell_lang:British English (UK)")
        press(s, "spell:dictionary")
        s.click_text("dict:add")
        subprocess.run(["xdotool", "type", "--delay", "40", "flibbertyx"], check=True)
        s.click_text("dict:save")
        waitfor(s, lambda: "flibbertyx" in s.snapshot("spell.words"), "word added in My dictionary")
        subprocess.run(["xdotool", "type", "--delay", "40", "quuxa quuxb"], check=True)
        s.click_text("dict:save")
        waitfor(s, lambda: {"quuxa", "quuxb"} <= set(s.snapshot("spell.words")), "two words at once")
        s.click_text("dict:cancel")
        s.click_text("dict:row:flibbertyx")
        s.key("Delete")
        waitfor(s, lambda: "flibbertyx" not in s.snapshot("spell.words"), "word removed in My dictionary")
        s.click_text("dict:close")
        press(s, "spell:on")  # off
        waitfor(s, lambda: s.snapshot("spell.on") is False, "spelling off")
        close_settings(s)
        type_in_cell(s, "wrldx colour")
        assert marked(s) == [], "off = no underlines"
        stop_edit(s)
        settings(s)
        press(s, "spell:on")  # on again
        waitfor(s, lambda: s.snapshot("spell.on") is True, "spelling on")
        close_settings(s)

    # 9. A second account has its own words.
    with Session(browser, testn=testn, outdir="shots") as s:
        s.sign_in("bob")
        s.open("sheets")
        type_in_cell(s, "wrld")
        waitfor(s, lambda: s.snapshot("spell.source") == "Server" and s.snapshot("spell.loaded") == "en-GB", "bob loaded")
        words = s.snapshot("spell.words")
        assert "wrld" not in words and "quuxa" not in words, words
        waitfor(s, lambda: marked(s) == ["wrld"], "wrld is marked for bob")
    print(f"PASS {browser}: spelling UK/US, names skipped, add/remove/import, off, reload, migration, second account", flush=True)


p = argparse.ArgumentParser()
p.add_argument("--testn", type=int, required=True)
p.add_argument("--remote", action="store_true")
a = p.parse_args()
if not a.remote:
    sys.exit(ship_and_run(__file__, sys.argv[1:], "/tmp/spell-sheets-input", shots_to=str(Path.home() / ".cache/starbase-shots/sp4")))
for browser in ("chromium", "firefox"):
    check(browser, a.testn)
