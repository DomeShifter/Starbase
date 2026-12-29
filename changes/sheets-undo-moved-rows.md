### Fixed
- Sheets: undo and redo check whether rows, columns or cells have moved since your change. If yours may stand elsewhere now, Sheets says so and changes nothing, instead of changing a colleague's cell that came in its place. Cells merged elsewhere on the sheet don't stop an undo.
- Sheets: an undo or redo that can't be done stays on your list. If the reason goes away, it works after all. Press it again straight away to skip that change and go on to the one before.
- Sheets: a .csv file that clearly holds no text, such as one that was only half written, is no longer opened as text and saved over. You are told that it can't be opened. A stray zero byte in a real text is no reason to refuse it. A text cut off in the middle of its last letter keeps its other accented letters.
- Sheets: when changes that weren't saved yet went into a copy while you were away, you are told on coming back that the copy exists and where it is. A later message about the file still names that copy.
- Sheets: "your changes are being saved again" is only said to people who can change the file.

Can now: undo after a colleague moved rows: Sheets says so when your cells may stand elsewhere
Area: Sheets
