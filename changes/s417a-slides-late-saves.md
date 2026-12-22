### Fixed
- card 417 | Slides: a save that failed is tried again only over the version it was typed on, so it can no longer replace a newer version or undo a Restore (it becomes a conflicted copy, with a message; in your own files when you can't add files to its folder); after looking at an older version nothing can be typed or saved until the current file has really been read, and a slow or failed read is said and tried again; what is typed while the folder is being moved is saved after the move; a refused save still counts as unsaved.

Can now: trust that Slides never replaces a newer version, or a restored one, with older unsaved work, and never loses what was typed while the folder was being moved.
Area: slides
