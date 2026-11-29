### Fixed

- Kanban: reloading the page, pasting a board link into a new tab, and Back/Forward reopen the same board (the address carries `?board=<id>`) instead of going to Drive.

### Added

- Kanban: an open board follows changes made by someone else (another person, or a script) within about 5 seconds, keeping scroll position and an untouched card dialog. If you have unsaved edits of your own, they are kept and a "Board changed by someone else" notice with a Reload button appears instead.
