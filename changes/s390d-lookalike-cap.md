### Changed
- Look-alikes: the check that leaves out every group holding a picture the person may no longer open now covers every file of a group, not only the first 200 of each version that the page lists (card 390, slice 4a). Today a kept answer is served only when nothing changed, so nothing a person sees changes; this makes serving an older answer safe in a later slice. A group the build gave no full file list for is never shown. The server log has a new `lookalikes served` line per answer (`waited_ms`, `built`, `why` = which part moved since the kept answer: `looks`, `access`, `requests`, `walk`, `start`, `none` or `empty`, `offset`); the background walk is now counted apart from requests for it. Answers are the same, byte for byte.

Can now: nothing new (structure)
Area: photos
