### Changed
- Structure (card 348, slice H1c): the eight answers the Drive screen gets about shared drives (the drives list, a new drive made, a drive's members and the people list, its Activity pages, a member save, Leave or Delete, and the two answers a move into a drive waits for) are now one `drives::Reply` kind in drives.rs, instead of eight loose kinds in the home screen's main file. Nothing moves on screen. Two small tests were added first: a drive notice told once leaves nothing queued, and a notice the bar timed out on is not shown again while the next one shows.

Can now: nothing new (structure)
Area: drive
