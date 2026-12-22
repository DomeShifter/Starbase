### Changed
- Structure (card 348, slice P0): the Photos screen's memory (`PhotoMode`) now gets its starting values from the compiler's derived `Default` instead of a 91-line hand-written list; the few slots that do not start empty (subfolders on, newest first, may add files, the two "last asked" times, pictures per frame, the picture memory limit, pictures asked for at once) say so in small types of their own. A test holds every starting value. Nothing changes on screen.

Can now: nothing new (structure)
Area: photos
