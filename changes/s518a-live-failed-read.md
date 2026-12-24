### Fixed
- Sheets: when the server couldn't read one of its own lists for a moment (the storage away) while a spreadsheet was open, everybody in it was told "No access", what they had typed and the server didn't have yet was thrown away, and the page stopped connecting. Now nobody's access changes on such a read: the server looks again at its next check. Opening a spreadsheet in that moment simply tries again.
- Somebody whose access really ended is still told at once; if the storage hiccups in that very moment, at the next check (30 seconds later at most, once the lists can be read).

Can now: keep typing in a spreadsheet while the storage hiccups, without being thrown out or losing what was just typed.
Area: sheets
