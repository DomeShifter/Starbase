### Fixed
- card 417 | Slides: a save that failed is tried again only over the version it was typed on, so it can no longer replace a newer version or undo a Restore (it becomes a conflicted copy, with a message); after looking at an older version nothing is saved until the current file has really been read; a refused save still counts as unsaved.

Can now: trust that Slides never replaces a newer version, or a restored one, with older unsaved work: that work is kept as a conflicted copy.
Area: slides
