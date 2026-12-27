### Fixed
- Sheets: changing one cell of a .csv or .tsv no longer rewrites the dates in the rest of the file the American way (31/05/2026 became 5/31/2026). Every date is saved the way it was written, also years first, two-digit years, dots and month names.
- Sheets: a date or time in a .csv or .tsv that could only be saved in another form (4 Sept 2026, 10:30:15.1234, 31/05/2026 24:00) stays text. It sorts and counts as text, and the file keeps it as it was.
- Sheets: a date such as 03/04/2026 in a .csv is read the way the file's owner writes dates (their region in Sheets' settings), and as 3 April when they never chose one. It is the same day for everybody who opens the file.
- Sheets: a new date in a .csv is written the way the file writes its other dates.
- Sheets: a .csv or .tsv opens with its columns wide enough for what stands in them, so dates and numbers don't show as #######. The file itself is not changed by that.
- Sheets: a .csv with more rows or columns than a sheet can hold opens to read only and says "View only". Until now the part that did not fit was lost at the next save.

Known limits: numbers with zeros in front (007), zeros at the end (1.50) and very long numbers in a .csv are still shortened when the file is saved. That follows in the next change.

Can now: change a cell in a .csv without its dates being rewritten
Area: Sheets
