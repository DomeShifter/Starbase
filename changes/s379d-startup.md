### Changed
- Server structure (card 379, slice B3): the code that starts the server, runs its timed jobs (Bin clean-up, scheduled backup, looking for files changed by hand) and stops it now sits in `start.rs` instead of the server's main file. No visible change: every line was moved as it was.

Can now: nothing new (structure)
Area: server
