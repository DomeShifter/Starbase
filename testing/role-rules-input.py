#!/usr/bin/env python3
"""Real input plan for the shared viewer/editor/owner rules (one Role for every app). NOT RUN YET:
the verify helper fills in the clicks with ~/.claude/tools/starbase_ui.py (Session) and runs it in
Chromium and Firefox on the slot's test server.

    python3 testing/role-rules-input.py --testn <n>

Set-up (as the owner, through the API): make one spreadsheet, one document, one presentation and
one photo album; share each with a second account as VIEW and with a third as EDIT; share the
album with the viewer as "viewer" and the editor as "editor".

Expect, signed in as the VIEWER:
  Sheets home: right-click the file -> Details: "Your access: Can view", no Share button,
    Versions tab has no Restore; Rename / Move to bin are not offered.
  Docs: the document opens read-only (no typing); the Share dialog shows the owner row as owner
    and offers no changes.
  Slides: the presentation opens view-only.
  Photos album: "You can view", no Add pictures, no Share/Rename.
Expect, signed in as the EDITOR:
  Sheets home: Details says "Can edit", Versions shows Restore, Rename and Move to bin work, no Share.
  Docs and Slides: editable; Share dialog read-only.
  Photos album: "You can add pictures", Add pictures shown, no Share/Rename.
A commenter (share a document as "comment"): Docs opens in comment-only mode; Slides now opens
view-only (before, Slides let a commenter type and the server refused the save).
Count changes from a baseline, never absolute numbers.
"""

import argparse
import sys

STEPS = __doc__


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--testn", type=int, required=True)
    ap.parse_args()
    print(STEPS)
    print("NOT IMPLEMENTED: verify helper writes the clicks with starbase_ui.Session")
    return 2


if __name__ == "__main__":
    sys.exit(main())
