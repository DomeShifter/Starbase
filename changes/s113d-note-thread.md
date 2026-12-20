### Fixed

Sheets (card 113, slice 2b): a note can no longer wipe out a comment thread. A cell holds one comment, and on a cell with a comment thread the right-click menu offered "Edit note" and "Delete note": writing a note there replaced the whole thread (the first comment, every reply, the dates and the resolved mark) and Delete note deleted it, even when the thread was someone else's. Insert › Note on such a cell opened an empty note box, and clicking away from it deleted the thread. Now the menu shows no note rows on a thread's cell, Insert › Note there opens the thread's reply box instead, and GridCraft itself refuses a note on a thread's cell ("This cell has a comment. Reply to it, or delete it before adding a note."). Deleting a thread goes through its own card's ⋮, which only offers Delete to people allowed to delete it; a resolved thread's folded card now has that ⋮ too, so it can be deleted without re-opening it first.

Can now: delete a resolved comment from its folded card, and no longer lose a comment thread by writing or deleting a note on its cell.
Area: sheets
