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
Not covered (not built in this PR): hover popover, "Ignore", soft-blue wave colour (engine change).
"""
import sys

if __name__ == "__main__":
    sys.exit("not written yet: steps above are the checklist for the verify helper (starbase_ui.py)")
