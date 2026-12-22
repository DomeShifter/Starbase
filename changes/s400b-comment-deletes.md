### Fixed

Sheets (card 400, part b): groundwork for "Can comment" in spreadsheets, which Sheets does not offer yet. The editor now has one place that decides who may delete a comment thread, the same rule as the Delete item on the thread's own card. Delete Comment, the Comments pane, Clear All, Clear Comments and Notes, deleting rows or columns and Remove Duplicates all go through it. For people who can edit a spreadsheet nothing changes: they delete any thread as before, and Undo brings it back. Someone who could only comment would be able to delete their own thread while nobody else has replied, and no one else's; a refused delete changes nothing in the spreadsheet and names the cell whose comment was kept. The check runs in the person's own window; the server has to check it as well before "Can comment" is switched on.

Can now: nothing new (structure)
Area: sheets
