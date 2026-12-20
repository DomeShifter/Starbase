### Changed
- Structure (card 348, slice S0): a guard test now records every name the test hook shows for the home screen and for Photos (1,061 key paths, read from a screen filled in with a move dialog, clipboard, details panel, music bar, preview, batch jobs and a Photos viewer). If a later slice moves a field and a name goes missing or changes, the test fails by name instead of a browser check silently going blind. The test hook code of Home and Photos can now be built in the desktop test build too. No field moves and nothing changes on screen.

Can now: nothing new (structure)
Area: all
