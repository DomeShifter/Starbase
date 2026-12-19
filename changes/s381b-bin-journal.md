### Fixed
- Delete forever and the hourly Bin clean-up mark the item's Bin record ("forgetting") and save it before anything is renamed; a crash in between is finished by the next hourly run (the item's version folders set aside, never one a live or held file uses). Bin records are never read as "empty" when bin.json can't be read (page, delete, Delete forever, put back).
