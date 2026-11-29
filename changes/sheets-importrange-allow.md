### Changed
- Sheets: IMPORTRANGE reads another spreadsheet only after someone who can open that spreadsheet allows it for this file (once per pair of files, as in Google Sheets). Until then, and when the person who allowed it can no longer open the source, the cells show #REF!. Imports refresh when the file is opened.

### Added
- Sheets: a bar under the toolbar names the files an IMPORTRANGE formula wants to read, with an Allow button; it shows "Loading" while the other file is read and the server's words if Allow is refused. Hovering an IMPORTRANGE #REF! cell says why (needs Allow, file not found, no such range, too large, circular).
