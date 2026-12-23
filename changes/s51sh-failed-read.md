### Fixed
- When the server couldn't read one of its own lists for a moment (the storage away) while somebody shared something, made an account or a public link, signed in or binned a file, the new list could be saved over the old one and every other entry was lost. Now nothing is written after such a read: the person is told it wasn't saved, and the next try works.
- Renaming or moving a file or folder, putting something back from the Bin and removing an account now happen whole or not at all when a list can't be read or saved: what was moved goes back, with its shares. A removal of an account that stopped half way is finished by the next try, and before anybody gets the same username.
- A new password or a removed single sign-on link now says so when the other devices or desktop apps couldn't be signed out.
- A move or put-back of many files that runs into this ends as failed instead of staying "running".

Can now: share, move files and manage people while the storage hiccups, without anyone's shares or accounts being lost.
Area: server
