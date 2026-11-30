### Fixed
- Extra folders (a NAS share mounted for an account) no longer slow Starbase down: they are never walked with the rest of the Drive. Each one is read one folder at a time when opened, and search inside one looks only there (stops after 200 matches).

### Added
- Drive lists the extra folders granted to you on the left, under "EXTRA FOLDERS".
