### Fixed
- Sheets, two people in one spreadsheet: a formula you were still typing kept its old addresses when somebody else inserted or deleted a row, a column or cells between your cell and the ones it points to, so it added up the wrong cells and nobody was told. Now Enter writes nothing then, and a box shows your formula so that you can enter it again.
- Sheets: with a cell's calendar open, picking a day wrote the date into another row after somebody inserted or deleted a row above. The calendar now closes when that happens.

Can now: type a formula or pick a date while somebody else inserts or deletes rows and columns, without it ending up pointing at, or standing in, the wrong cells.
Area: sheets
