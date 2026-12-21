### Changed
- Structure (card 348, slice H1a): the shared drives part of the Drive screen's memory (the drives list, the New shared drive box, the Members and Activity windows and the Leave / Delete question) now lives in its own small record in drives.rs instead of among the 117 slots of the home screen. Nothing moves on screen, no name the test hook shows changed, and the key guard from slice S0 now also walks the shared-drive keys.

Can now: nothing new (structure)
Area: drive
