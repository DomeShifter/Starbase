### Fixed
- Sheets: typing done in the last seconds before the server restarts is no longer lost. When the server stops it takes no new changes, saves every open spreadsheet that has unsaved changes, and only then ends; open tabs reconnect and carry on (card 419). If a file can't be saved at that moment, its last changes are kept in a copy next to it and the tab says so.

Can now: keep typing in a spreadsheet while Starbase restarts for an update, without losing the last seconds.
Area: sheets
