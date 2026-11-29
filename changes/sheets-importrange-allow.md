### Changed
- Sheets: IMPORTRANGE reads another spreadsheet only after someone who can open that spreadsheet allows it for this file (once per pair of files, as in Google Sheets). Until then, and when the person who allowed it can no longer open the source, the cells show #REF!. Imports refresh when the file is opened.
