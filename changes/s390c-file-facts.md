### Changed
- Look-alikes: each picture's date, as read from the picture file, is now kept in the photos index (a new table, no index version change), so the first Look-alikes build after a server restart or update no longer reads every grouped picture again from the share (card 390, slice 3a). A stored date is used only while the picture's size and modified time are the ones it was read with; changing, moving or removing a picture forgets it at once, and a refused Keep forgets the dates of its group. The answer is the same, byte for byte; the `lookalikes stages` log line now counts `E_stored`, `E_stored_new` and `E_stale`.

Can now: open Look-alikes right after a server update without waiting for every picture's date to be read again
Area: photos
