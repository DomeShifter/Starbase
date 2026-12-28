### Fixed
- Backups: a server connected to a folder that already has backups in it no longer removes them; only its own old backups are cleaned up. After this update, backups made before it stay until you delete them.
- Backups: the space of a removed backup now becomes free in a later clean-up, usually about a week later, so the backup folder can grow for a while; update every server that uses the same folder.
- Backups: when part of the backup folder can't be read, Starbase now says so and changes nothing, instead of treating those backups as damaged or their files as no longer needed.
- Backups: a backup is no longer marked as damaged once its missing files are back.
- Backups: when part of a backup is missing, a restore now brings back everything else and names what it left out, also when a whole folder is missing.
- Backups: when you type a recovery key and the folder is empty, Starbase now asks if the right disk is mounted, and changes nothing.
- Backups: a settings file that Starbase can't read is no longer replaced by a new one, so the recovery key in it isn't lost.
- Backups: a full data disk no longer makes Starbase start a backup every minute.

Can now: connect a new server to your old backups without losing any
Area: Server
