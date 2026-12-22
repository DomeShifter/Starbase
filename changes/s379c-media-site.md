### Changed
- Server structure (card 379, slices B5 and B6): the functions that give Drive its file pictures (and the one that adds sheets to a spreadsheet) now sit in `media.rs`, and the ones that send the web app's own files in `site.rs`, instead of the server's main file. No visible change: every line was moved as it was.

Can now: nothing new (structure)
Area: server
