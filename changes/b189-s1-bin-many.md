### Changed
- Moving files to the Bin now goes through one server step that can take many items at once
  (card 189, part 1 of 5). For one item nothing changes; for many, the Bin list, the file ids and
  the folder ids are each saved once per 200 items instead of once per item, so other people's
  views are not rebuilt after every single file. Each file still gets its own Bin entry.
