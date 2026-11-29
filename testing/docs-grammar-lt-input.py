#!/usr/bin/env python3
"""Real-input check of Docs grammar through the server route (board card 77 part 2), Chromium + Firefox.

Needs a test server started with a LanguageTool container and STARBASE_LANGUAGETOOL_URL set
(see PR #275 for the compose lines). Uses the shared click library (starbase_ui.py) and reads
the hook snapshot's `grammar` entry (stardocs/app/src/grammar.rs): on, via "server", state,
allowed, sent, answered, findings, waiting, error, recent[{text, marks[{rule,start,end}]}].

Steps (each browser):
 1. new Doc with &test: grammar.on true, via "server", state "ready", allowed true.
 2. type "Their is a apple." then wait 3 s: grammar.recent has that text with >= 1 mark
    (expect rules like a/an); screenshot <browser>-lt-underline.png (blue wavy-ish line).
    While typing (< 1 s pauses) grammar.sent must not grow per key (one call after the pause).
 3. right-click the underlined "a" (rect from the hook, never guessed): the menu shows the message
    and "Suggestion: an"; click it: the text becomes "Their is an apple." and, after the pause,
    the newest grammar.recent entry for it has no mark on "an".
 4. Settings > Spelling: target "spell:grammar" checkbox; untick, reopen the Doc: grammar.on false,
    no marks, sent stays 0. Tick it again afterwards.
 5. Server without LanguageTool (unset URL): grammar.state "off", findings 0, error null, no
    error message on screen.
 6. view-only link: grammar.allowed false and sent 0.
 7. colour: the grammar mark is a soft blue WAVE (#4A86E8), spelling stays a red wave
    (screenshot light + dark; type "Their is a apple teh." for both on one line).
 8. right-click the blue-marked word: menu shows "Ignore" (context item place "Ignore"); click it:
    the mark disappears at once and stays gone after typing elsewhere; a NEW identical sentence
    in another paragraph is not marked either (same text + message = ignored for the session);
    reload the Doc: the mark is back (session only).
Not built yet: hover popover (message + suggestions on hover/click without right-click).
"""
import sys

if __name__ == "__main__":
    sys.exit("not written yet: steps above are the checklist for the verify helper (starbase_ui.py)")
