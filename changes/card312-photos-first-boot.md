### Changed

- Server: the Drive file list no longer holds up other requests (Photos too) while it checks a big library: when nothing was added or removed since the last list, it is answered without the server-wide lock (card 312).
