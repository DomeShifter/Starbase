### Fixed

- Tests: the Photos "Scan now" test no longer waits on the file watcher, which the CI runner can run out of when the whole test suite runs; it asks for a rescan and waits for it (card 185).
