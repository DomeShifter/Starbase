### Added
- Sheets opens a public link (`/?view=public#pl=...`) in a read-only viewer: the file's name, a "View only" badge or a Download button, the grid with its formula bar and the sheet tabs. It asks the server only for the link's meta and content, re-checks every minute and when the tab comes back, and clears the document when the link is turned off or expires.
