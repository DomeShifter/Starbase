### Added

- Server: a folder change source (card 26-A, first part). On a local disk the server is told of changes as they happen (stable for 2 s, one report per folder at a time) and drops only that store's kept file lists; a network share is marked "checking every few seconds" with no watcher; a missing folder or mount is "unavailable". The owner can read each folder's method at `GET /api/storage/watch` (for Settings > Storage later).
