### Server folders: the Bin lives on the share (card 173)

- Deleting something inside a server folder (a NAS share) now moves it into a hidden `.starbase-bin` folder at the top of that share: an instant rename on the share's own disk. Before, it was copied to the server's own disk while every other request waited, which for a big folder froze Starbase for minutes and could fill the server's disk.
- The Bin page lists these items together with the rest, exactly as before; Restore renames them back, and Empty Bin and the 30-day clean-up delete them from the share.
- The Bin record is now written before the move, so a crash never leaves an item in a Bin with no record. An item found in a Bin without a record counts its 30 days from when it was first seen, never from the file's own (possibly years-old) date.
- Moving to the Bin is never a copy any more: if something can't be renamed into its Bin, it is refused and left where it was.
- Putting back an item that was binned to the server's disk before this change still works: the copy now runs on its own, without holding up other requests, and the item appears when it is done.
- The hidden Bin on a share is not included in Starbase's backups (the NAS's own snapshots cover the share).
