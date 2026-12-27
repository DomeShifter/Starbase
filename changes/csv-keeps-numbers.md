### Fixed
- Sheets: changing one cell of a .csv or .tsv no longer rewrites the numbers in the rest of the file. 007, 1.50, 1,000, 12.50%, 1e5, 5 13/32, account numbers of 20 digits, true and words with a space in front are saved the way they were written.
- Sheets: numbers in a .csv or .tsv look the way the file writes them (1.50, 1,000, $5.00, 12.50%, +1.5, 1 10/16) and count in totals and charts. So do measurements such as 0.30000000000000004 and 1.5e-05, and numbers with spaces or a tab around them; those stay in the file and are not shown in the cell.
- Sheets: in a .csv or .tsv, a code with zeros in front (007) and a whole number of more than 15 digits are text, so they keep their digits. Totals leave text out.
- Sheets: a price such as 2.555 written over 1.50 in a .csv keeps all its decimals, whether it is typed, pasted, filled or replaced. A date, a time or a formula written over 1.50 is saved as what it is, and a time such as 10:30:15.1234 keeps its part of a second.
- Sheets: a .csv too big for a sheet that is dropped into an empty tab no longer says "View only" while it is saved as an .xlsx.

Known limits: an amount in another currency than $ (£5.00) is text, as before. In a file with more than 4,000 different numbers written in an unusual way (- 5, $-5.00, 12.5e-05), the ones after that keep their value but are saved in a plainer way; Sheets says so when it opens the file. The file's fields are kept, not every byte. Saving a changed .csv or .tsv leaves out quotes that weren't needed, ends every line the Windows way, fills short lines up, leaves out empty columns and lines at the end, and writes UTF-8 without a mark.

Can now: change a cell in a .csv without its codes and prices being rewritten
Area: Sheets
