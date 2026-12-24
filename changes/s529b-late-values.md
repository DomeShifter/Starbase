### Fixed
- Sheets: when somebody else puts in, takes out or sorts rows or columns before your own change has reached the server (a slow line, or no connection), your value no longer lands in the wrong cell. It is not put in, and a message names the cell and the text, so you can put it where it belongs now. The same goes for formulas, fills, formatting and cleared cells.
- Sheets: values that couldn't be put in are now all named in full in one message, however many there are.
- Sheets: something you did on a sheet that somebody has just deleted is no longer done on another sheet.

Can now: work with somebody in one spreadsheet on a bad connection without a value landing in the wrong row
Area: sheets
