### Fixed
- When the server couldn't read one of its own lists for a moment (the storage away) while somebody shared something, made an account or a public link, signed in or binned a file, the new list could be saved over the old one and every other entry was lost. Now nothing is written after such a read: the person is told it wasn't saved, and the next try works. A new password or a removed single sign-on link now says so when the other devices couldn't be signed out.

Can now: share, add people and make public links while the storage hiccups, without anyone else's shares or accounts being lost.
Area: server
