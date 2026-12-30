### Added
- Backups: when the last good backup is more than three days old and new ones fail, the owner of the server sees it above the files in Drive: the date of the last good backup, why it stopped, and a button to the backup settings. It goes away by itself once backups work again.

### Fixed
- Backups: when a backup fails because the disk is full or Starbase can't write in the backup folder, Settings now says so.
- Backups: a backup that was cut off, for example because the server stopped, is tried again after an hour instead of a minute after every start.
- Backups: after the server's clock ran ahead and was set right, backups go on at once instead of waiting for that later date.

Can now: see in Drive that your backups have stopped, and why
Area: Drive, Server
