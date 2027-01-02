### Fixed
- Backups: when the list of a folder in the backup folder is damaged (a failing disk, a file cut short), older backups stay as they are. Before, after a week Starbase wrote them over, and that folder was empty in them from then on.
- Backups: a folder whose list is damaged is read again from Drive, so the next backup has it whole. Before, every new backup lacked that folder, and still said "Backed up".
- Backups: a cut-short file with folder lists in the backup folder no longer stops every backup.
- Settings, Backups: a damaged backup says which files or folders aren't in it, and what to do: choose a new, empty folder for backups and keep the old one. It no longer says that somebody deleted files.

Can now: see which folders a damaged backup lacks, and keep the older backups when the backup disk goes bad
Area: Settings
Card: 718
