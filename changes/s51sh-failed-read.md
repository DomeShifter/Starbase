### Fixed
- When the server couldn't read one of its own lists for a moment (the storage away) while somebody shared something, made an account or a public link, signed in or binned a file, the new list could be saved over the old one and every other entry was lost. Now nothing is written after such a read: the person is told it wasn't saved, and the next try works.
- Renaming or moving a file or folder and putting something back from the Bin now happen whole or not at all when a list can't be read or saved: what was moved goes back, with its shares.
- Making or removing an account is refused, with nothing changed, when a list it needs can't be read.
- A new password or a removed single sign-on link now says so when the other devices or desktop apps couldn't be signed out.
- A put-back of many files that a restart cut off waits for the next start when the Bin can't be read then.

Can now: share, move files and manage people while the storage hiccups, without anyone's shares or accounts being lost.
Area: server
