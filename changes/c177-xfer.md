### Changed
- Moving or copying a big folder between NAS server folders no longer stops everyone else: the copy runs in the background as a job (at most two at a time, the others wait), and the reply comes back at once. Moves on one disk are still instant.
- Copying a folder (or a file over 64 MB) is now such a job too; so is putting something back from the Bin across disks.
- While something is being moved, renaming, deleting, sharing or moving it again (or moving things into it) is refused with "'Big' is being moved. Try again when it has finished."; saves to files inside it are refused too.

### Fixed
- A move stopped half way (server restart, full disk, Cancel) never leaves half a folder or two copies: each finishing step is recorded first and a restart finishes or rolls back by that record. Not enough free space (other running jobs counted) is said before anything is copied.
- Files changed on the share during a move are copied again (up to three rounds); a folder that keeps changing is not moved.
