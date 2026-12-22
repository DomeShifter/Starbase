### Changed
- Structure (card 348, slices H3a and H3b): what the Drive screen remembers for big moves (the moves on the job bar, whether the server was asked for moves left running, and the failure note) now sits in one `bigmove::BigMoves`, and the same for many-file jobs (Bin, Move and Restore of many files) in one `batch::Batches`, instead of five loose fields in the home screen's main file. Nothing changes on screen.

Can now: nothing new (structure)
Area: drive
