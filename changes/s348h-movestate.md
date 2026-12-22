### Changed
- Structure (card 348, slice H2): the Drive screen's memory for moving files (the "who loses access" question for a move into or out of a shared drive, the "this gives it to someone else" question, and the Move to… folder picker) now sits in one `drive_move::MoveState` in drive_move.rs, instead of four loose fields in the home screen's main file. Nothing changes on screen.

Can now: nothing new (structure)
Area: drive
