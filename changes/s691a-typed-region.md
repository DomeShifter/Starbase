### Changed

- Sheets: dates and numbers you type in a panel are now read the way your Locale writes them, as in a cell. With the Locale set to United States, 3/4/2026 in a "Date is", "Date is before" or "Date is after" rule is 4 March, no longer 3 April. With a decimal comma, 1,5 in a pivot table filter, a rule or a chart axis is one and a half, no longer 15 or refused. The panels also write dates and numbers back the way you type them, and a date written year first (2026-03-04) always works. Rules and filters you already saved keep their meaning. One exception: in a condition for numbers, such as "Greater than", a date with slashes is still not read as a date but as a division (3 divided by 4 divided by 2026). Use one of the "Date is" conditions for dates.

### Fixed

- Sheets: opening a colour rule that compares with another cell or a calculation (=B1, =2*3) and pressing Done no longer turns it into the text "B1".
- Sheets: opening a data validation rule from Excel for a text length or a whole number no longer changes it. It changes only when you change something in it; it then becomes a rule for numbers, because the panel has no text length or whole number yet.

Can now: type dates and numbers in Sheets' rules, pivot filters and chart axes the way your Locale writes them.
Area: Sheets
