### Fixed
- When somebody uploads or restores a version of an open spreadsheet that Starbase can't open (it has a password or is damaged), that file stays exactly as it is. Before, the next change on screen was saved over it. Everybody with it open is told, sees the earlier contents to view only, and can type again as soon as a version that opens is there. Typing that wasn't saved yet goes into a copy.
- When a share or disk stops answering for a moment while a spreadsheet on it was replaced, Starbase waits and tries again. If it lasts, it says once that the file can't be read right now.
- When an earlier version of a .csv is restored just as somebody adds a second sheet to it, the message now tells both things.
- When a spreadsheet becomes view only while you are typing in a cell, the message has the words you typed. Before, they were gone when you pressed Enter.

Can now: trust that a spreadsheet you put on the server is never replaced by an older one that was still open on somebody's screen.
Area: Sheets
