### Fixed

- Server tests now delete the temporary folders they make when they finish, instead of leaving
  them behind until the build machine's temporary space filled up and unrelated tests failed with
  "No space left on device".
