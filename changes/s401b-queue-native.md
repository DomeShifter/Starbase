### Changed

- Structure (card 401, slice S2a): the list of changes a Sheets tab keeps until the server has confirmed them, and what each message from the server does to that list, moved out of the browser-only live.rs into the shared sync code, where it can be tested without a browser. Nothing works differently. Tests now pin how it behaves: the order changes go out, sending again after a reconnect, a replaced file, a confirmed or refused change, typing, undo and redo while something waits. Two faults the next slice fixes are written down as tests that are switched off until then.

Can now: nothing new (structure)
Area: sheets
