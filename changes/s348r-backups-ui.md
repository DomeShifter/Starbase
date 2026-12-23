### Changed
- Structure (card 348, slice A2b, first half): the nine answers the server gives the Backups tab of Settings (the settings, the backup list, whose folders are in it, the recovery key, what a delete frees and so on) are now one kind of their own in `account/backups.rs`, and what each one changes sits in the new `account/backups_ui.rs`, instead of in the big Account file. Nothing changes on screen, and the same questions go to the server in the same order.

Can now: nothing new (structure)
Area: account
