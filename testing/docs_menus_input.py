#!/usr/bin/env python3
"""Real-input check for shared parts steps A+B (written by the build helper, NOT run yet).

Run with the kit:  ~/.claude/tools/starbase-browser-kit run docs-menus testing/docs_menus_input.py
in Chromium and Firefox. Steps (positions come from the test hook's targets, never guessed):
 1. Open a Docs document with some text and one picture (seed it with testing/seed.py).
 2. Right-click inside the text: the menu must use Sheets' rows (icons column, 14 px text,
    32 px rows, grey shortcut hints at the right, light dividers). Crop it.
 3. Hover "Insert"/"Synonyms" style submenus if present: same rows and the right arrow.
 4. Click the picture, right-click it: Crop image, Size and rotation, Rotate >, Text wrapping >,
    divider, Alt text, Replace image, Reset image, all with the same rows. Crop it.
 5. In a table cell, right-click: Insert > and Delete > open submenus with the same rows.
 6. Open Sheets, right-click a cell, crop the menu. Stack the Sheets crop over the Docs crops
    into one picture for James (same row height, text size, icon column, dividers).
 7. Every menu: click, type and wheel-scroll the page afterwards (the page still works).
"""
from starbase_browser import session  # noqa: F401  (the kit's session helper)

TARGETS_TEXT = ["Cut", "Copy", "Paste"]
TARGETS_PICTURE = ["Crop image", "Size and rotation", "Rotate", "Text wrapping", "Alt text", "Replace image", "Reset image"]

if __name__ == "__main__":
    raise SystemExit("not written out yet: follow the steps in the docstring with starbase_ui.py clicks")
