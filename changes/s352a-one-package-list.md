### Changed
- Checks (card 352, slice S1): every check on GitHub now uses one list of packages (`SS_CRATES` in `starsheets.yml`). Four crates (api, clipboard, cmdsearch, templates) were in no list, so their tests never ran before a merge; they are now tested, formatted and linted like the rest. `scripts/check-ci-packages.py` fails when a crate is missing from the list, and when a crate's tests did not run. The Kanban test count is read from the test run itself instead of building the app's tests a second time.

Can now: nothing new (structure)
Area: all
