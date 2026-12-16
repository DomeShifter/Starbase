### Changed
- Server: the Drive's full file list now reads the shared folder without holding the server's lock (card 312, slice 1), so a slow network share no longer makes other people's requests (photos, saves, folders) wait. A list whose reading was overtaken by an upload, move or rename is read again, never applied.
