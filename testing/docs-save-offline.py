"""Card 174 step 2a: Docs offline save + unsent-changes bar, real input (verify helper runs it).

Run: ~/.claude/tools/starbase-browser-kit run n174s testing/docs-save-offline.py
Each browser (Chromium, Firefox) x look (light, dark) x width (1280, 640):
1. Open a new document from the home screen (docs/?new=1&test), type "hello", wait for saveIcon "saved".
2. Block api/files/* (route abort). Type " offline". Expect within 10 s: test hook saved == "offline",
   offlineBar true, target save:offline-bar present, bar text "Offline: kept here, sent when you're back".
3. Unblock. Expect saved == "saved" within 35 s with no click, offlineBar false.
4. Block again, type " kept", wait for "offline", close the tab. Unblock, open the same file (&test).
   Expect unsent == "Unsent changes from earlier today found", targets save:unsent-discard (left)
   and save:unsent-send (right). Click Send: document shows "hello offline kept", saveIcon "saved".
5. Repeat 4 but click Discard: bar gone, document unchanged, reopening shows no bar.
6. Sign in as a second user on the same browser profile and open the file: no unsent bar.
Shots: one per step, small size.
"""
from starbase_browser import session  # noqa: F401  (kit-provided)

raise SystemExit("not written out yet: the verify helper fills in the clicks from the docstring steps")
