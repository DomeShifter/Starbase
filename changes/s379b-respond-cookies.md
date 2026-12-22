### Changed
- Server structure (card 379, slice B1): the functions that write the server's answers, the ones that set and read its cookies, and the one that writes a date as text now sit in three small files of their own (`respond.rs`, `cookies.rs`, `clock.rs`) instead of the main file and the Photos part. No visible change: every line was moved as it was.

Can now: nothing new (structure)
Area: server
