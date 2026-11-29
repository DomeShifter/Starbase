### Changed
- Saving over an existing file now has to say which version it was made from. A save with no `If-Match`, or an empty one, is refused (428) instead of silently replacing the file; `If-Match: *` replaces it on purpose, and a stale version still keeps your copy as before. Docs, Slides and Sheets show "Not saved" instead of sending a save without a version.
