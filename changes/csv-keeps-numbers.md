### Fixed
- Sheets: changing one cell of a .csv or .tsv no longer rewrites the numbers in the rest of the file. 007, 1.50, 1,000, 12.50%, 1e5, 5 13/32, account numbers of 20 digits, true and words with a space in front are saved the way they were written.
- Sheets: numbers in a .csv or .tsv look the way the file writes them (1.50, 1,000, $5.00, 12.50%) and can be calculated with. A field that could only be saved in another form is text: zeros in front (007), a whole number of more than 15 digits, a plus sign, 1e5.
- Sheets: measurements in a .csv or .tsv stay numbers, so totals and charts count them, and they are saved the way they were written: 0.30000000000000004, 1.5e-05, 2.3E-7. So do numbers with spaces around them (a, 1.5); the spaces stay in the file and are not shown in the cell.
- Sheets: a price such as 2.555 typed over 1.50 in a .csv keeps all its decimals, and a time such as 10:30:15.1234 keeps its part of a second.
- Sheets: a .csv too big for a sheet that is dropped into an empty tab no longer says "View only" while it is saved as an .xlsx.

Known limits: a measurement with more digits than a number can hold loses the last ones, and 12.5e-05 is saved as 0.000125. The file's fields are kept, not every byte. Saving a changed .csv or .tsv leaves out quotes that weren't needed, ends every line the Windows way, fills short lines up, leaves out empty columns and lines at the end, and writes UTF-8 without a mark.

Can now: change a cell in a .csv without its codes and prices being rewritten
Area: Sheets
