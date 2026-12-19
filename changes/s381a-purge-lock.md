### Fixed
- Bin clean-up (card 381 A): the hourly run no longer holds the store lock while it writes its status file or checks deleted shared drives on a slow NAS (screens no longer freeze for seconds). A shared drive that comes back meanwhile, or whose folder can't be read, keeps its Bin records and Activity. An unreadable status file pauses the clean-up instead of starting it over.

Data checklist:
- Writes: bin.json (Bin records of deleted shared drives dropped) and bin-purge.json (the clean-up's status). Also removes Activity feeds of drives that are gone.
- bin.json: written only under the store lock, after each drive is checked again there (plainly not there = NotFound). If bin.json can't be read, nothing is written.
- bin-purge.json: written under its own per-folder lock (PURGE_STATE), never the store lock. Can't read it or can't save it = paused, nothing deleted, the file is not written over.
- Unavailable vs empty: a drive folder that can't be read counts as still there (test: an_unreadable_drive_folder_keeps_its_records).
- Concurrency: a drive back between the unlocked check and the lock keeps everything (test: a_drive_back_between_the_check_and_the_lock_keeps_its_records). Resume takes the store lock, then PURGE_STATE; the run never takes the store lock while it holds PURGE_STATE.
- Partial failure: a crash at any point leaves the records for the next run (startup or hourly) to tidy; nothing is lost.
- Identity, ownership, undo, client trust, privacy: n/a (server job, no request input, no Undo).
