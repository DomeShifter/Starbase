### Fixed
- Server tests: copy places (two copies at once) are now counted per library, so tests running side by side no longer hang each other; the server itself has one library, so its limit is unchanged (card 233).
- Server tests: the put-back-across-disks test no longer fails when the machine is busy. Its copy never waited for the store lock; each file is synced to disk, so under load it simply copied slowly. The test now fails only if the copy stops making progress, and holds the lock just for the first 30 files so other tests are not kept waiting (card 233).
