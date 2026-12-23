### Changed
- Server structure (card 379, slice B7): the check every files, folders and Bin request passes (who is asking, and may they) now sits in its own file, `gate.rs`, instead of the server's main file. No visible change: every line was moved as it was. New: two tests that ask this check directly (someone not signed in is refused; an editor cannot do what only the owner may).

Can now: nothing new (structure)
Area: server
