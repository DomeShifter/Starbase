### Fixed
- Your place in a shared spreadsheet now goes along with its row and column when somebody else inserts, deletes or moves whole rows or columns, with a cell open and without. Before, what you typed next could go over the value of another row, without a word (card 706).
- When somebody deletes the row or column you are in, a message says so before you type on, also while you are typing. When they delete the sheet you are on, a box says which sheet you are on now.
- After a lost connection your place stays at its address, and a message asks you to look if your row or column may have changed. A formula you were typing is then not entered if a sheet it points to changed; its text waits in the bar. The same after somebody sorts. When somebody undoes something, your place goes along with a row that was put back, and your own Undo no longer brings a message about somebody else.
- When the cell you are typing in may have moved, you can go on typing. The text of that cell is still not entered, but the message about it now waits in a bar that takes no keys, and Enter goes to the next cell. Before, a box swallowed the next value and the values after it landed one row too high. The message names the cell where it is now and has a "Copy text" button for what you typed.
- The newest message in that bar shows first. An update of Starbase does not reload the page while a message about something you typed that was not entered is still open.

Can now: go on typing in your own row while others insert and delete rows; copy the text of a cell that could not be entered from the message.
Area: Sheets
