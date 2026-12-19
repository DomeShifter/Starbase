### Changed
- Sheets (card 328, step 2c): no visible change. A big sheet with many formatting-only cells opens with far fewer small memory requests: each row's list of cells is made at the size the file says it will need instead of growing step by step, and the reader reuses one list for every row. What is stored, saved and shown is exactly the same.
