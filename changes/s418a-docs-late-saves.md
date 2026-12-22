### Fixed
- card 418 | Docs: a save that failed is tried again only over the version it was typed on, so it can no longer replace a newer version or undo a Restore (it becomes a conflicted copy, with a message). Send on the unsent-changes bar waits for a save on its way. A damaged file, a text file named .docx, or a locked file after Cancel shows why it did not open and is never written over. A refused save still counts as unsaved. When you can't add files to the folder, the copy goes into your own files.

Can now: trust that Docs never replaces a newer version, a restored one or a file it could not open with older or blank content.
Area: docs
