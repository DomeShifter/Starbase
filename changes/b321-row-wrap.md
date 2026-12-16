### Fixed
- Sheets: a row no longer grows to two lines when its text fits on one. The row height was worked out from a width table that counted capital letters about 12% too wide, so a column up to 20 px wider than the text still doubled the row. It now uses the real widths of the font the grid draws.
