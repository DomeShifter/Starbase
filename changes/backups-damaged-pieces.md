### Fixed
- Settings, Backups: when a small part of a backup is damaged, a restore now brings back every other file. The page names the first ten it can't bring back, and a file in the restored folder names them all. Before, one damaged spot stopped the whole restore.
- Settings, Backups: a restore that stops now says why: the disk is full, the backup folder can't be reached, or the files couldn't be written. Nothing is left half restored then: the new folder appears only when everything is in it. Before, all of these said that pieces were deleted outside Starbase.
- Settings, Backups: while a restore runs, the page shows how many files are copied so far, also after a proxy in front of Starbase has cut the connection.

Can now: get the rest of the files back from a backup that is partly damaged, and see how far a restore is
Area: Settings
Card: 704
