#!/usr/bin/env python3
# Last updated: 2026-12-01T17:15:44Z
"""Real-input check of card 143 (one default font for new files: Roboto). NOT RUN YET (build helper wrote it;
the verify helper finishes and runs it with starbase-browser-kit, Chromium + Firefox, light + dark).
Steps and expectations:
 1. Drive "+ New" > Spreadsheet: toolbar font box says "Roboto", size 10; type "Hello" in A1, Enter: drawn in Roboto.
 2. Drive "+ New" > Document: toolbar says "Roboto" 11; Format > Paragraph styles > Heading 1..3 show Roboto;
    type "Hello" then Ctrl+I "italic": after a few seconds the italic is a real Roboto italic (never invisible).
 3. Drive "+ New" > Presentation: click the title placeholder: toolbar says "Roboto"; body placeholder the same.
    The tab is not marked unsaved before typing; Edit > Undo is greyed (no undo step for the font).
 4. Each app's File > New gives the same as 1-3.
 5. Templates (Drive > Templates) keep their own fonts; an existing Arial doc / Inter deck / Arial sheet opens unchanged.
 6. Save, close, reopen the new Doc and deck: still Roboto.
Test-hook text checks to prefer over pictures: Docs/Slides format state "font" == "Roboto"; Slides fonts list has
"Roboto" and "Inter"; Sheets current font == "Roboto". Shots: crop the toolbar font box + first text line per app."""
import os, sys
sys.path.insert(0, os.path.expanduser("~/.claude/tools"))
import starbase_ui as ui  # noqa: F401  (the verify helper fills in the clicks with starbase_ui + the test hook)

if __name__ == "__main__":
    print(__doc__)
    sys.exit("not written yet: see the steps above")
