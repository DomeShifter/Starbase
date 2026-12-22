### Changed
- Structure (card 348, slice H5): what the Drive screen remembers for the search box and the quick finder (the words typed, the files whose text matched, how many matched, and the Alt+/ and Ctrl+/ window) now sits in one `search::SearchState` in home/search.rs, instead of five loose fields in the home screen's main file. Nothing changes on screen.

Can now: nothing new (structure)
Area: drive
