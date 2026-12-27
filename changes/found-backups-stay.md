### Fixed
- Backups: a server connected to a folder that already has backups in it no longer removes them; only its own old backups are cleaned up. After this update, backups made before it stay until you delete them.
- Backups: in a folder that also holds backups from another server, the space of a removed backup is freed about a day later.
- Backups: when you type a recovery key and the folder is empty, Starbase now asks if the right disk is mounted, and changes nothing.
- Backups: a settings file that Starbase can't read is no longer replaced by a new one, so the recovery key in it isn't lost.
- Backups: a full data disk no longer makes Starbase start a backup every minute.

Can now: connect a new server to your old backups without losing any
Area: Server
