### Fixed

- Uploads: a folder the server can't make at that moment, or whose request a proxy in front of the server answers with an error page, is asked for again. Before, everything in it was left out at once.
- Uploads: a small file that a proxy's error page refuses is tried again too, instead of failing at the first.
- Uploads: a file that failed because its answers got lost says that it may be there already.
- Uploads: when a file is sent again after a lost answer, a colleague's change made meanwhile keeps their name as the last change.

Can now: upload a folder through a busy server or proxy without losing everything in it to one refusal.
Area: Drive
