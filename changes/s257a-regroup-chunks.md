### Changed
- Photos › People: after naming, merging or removing faces, the background regrouping now writes
  only the faces whose group really changes, 500 at a time, instead of rewriting every face in one
  go (card 257, part 1 of 3). Other People requests no longer wait behind it (on a 100,000-face
  library it held the database for over a minute). Grouping results are unchanged. If the server
  stops mid-way, the regrouping is finished when it starts again.
