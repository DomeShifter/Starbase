### Changed
- Server structure (card 379, slice B4): the code behind Settings > Storage (which folder the files are kept in) and Settings > Backups (settings, list, restore, delete) now sits in `storage_api.rs` and `backup_api.rs` instead of the server's main file. No visible change: every line was moved as it was. The start-up test now fails instead of hanging when the health check never answers.

Can now: nothing new (structure)
Area: server
