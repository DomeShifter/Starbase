### Changed
- Server structure (card 336, slice 1): the server now has one list of its endpoints (`routes.rs`), with each one's owner, sign-in rule, body limit, whether it can change the file list and its access check. Nothing reads it yet; tests prove it gives the same answers as today's hand-written checks and that every endpoint the server answers is on it. No change in behaviour.
