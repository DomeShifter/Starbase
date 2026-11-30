### Changed
- Sheets: IMPORTRANGE changes travel along chains of imports (A into B into C), also through a file in the middle that nobody has open, up to 10 files deep. Two files importing each other's cells show "circular" instead of passing changes back and forth.
