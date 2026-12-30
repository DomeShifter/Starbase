### Added
- Backups: when the last good backup is more than three days old and new ones fail, the owner of the server sees it above the files in Drive: the date of the last good backup, why it stopped, and a button to the backup settings. It goes away by itself once backups work again. A backup that has been running for more than a day is named as that, with the day it started.

### Fixed
- Backups: when a backup fails because the disk is full or Starbase can't write in the backup folder, Settings now says so.
- Backups: a backup that was cut off, for example because the server stopped, is tried again after an hour instead of a minute after every start.
- Backups: after a restart, the daily backup waits five minutes, so that a disk or share that comes up later is there. On a new installation the first backup still starts right after the setup.
- Backups: a good backup no longer counts as failed when only the old ones couldn't be removed. The server's log says why they stayed.
- Backups: after the server's clock ran ahead and was set right, backups go on at once instead of waiting for that later date.

Can now: see in Drive that your backups have stopped, and why
Area: Drive, Server
