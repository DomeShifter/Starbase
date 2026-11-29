### Changed

- Starbase Docs: menu and right-click Paste follow the Paste standard (as Sheets): Docs' own copy pastes at once, else the clipboard is read where the browser allows, else a "Press Ctrl+V now" prompt; the desktop app reads the clipboard directly.

### Fixed

- Starbase Docs: copying text (Ctrl+C, Ctrl+X, right-click Copy/Cut) now reaches the clipboard on plain http addresses too, so text copied in one document pastes into another; formatting goes along as HTML. Sheets uses the same shared copy bridge (crate starbase-clipboard) instead of its own page script.
