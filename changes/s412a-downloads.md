### Fixed
- Sheets: File > Download > Web page (.html) leaves out hidden columns as well as hidden rows, in every sheet (it used to leave out columns only when the sheet had a picture or chart). That covers rows and columns hidden by hand, by a filter or by a closed group. A merged cell that crosses a hidden column is as wide as what is left of it, and a line break inside a cell stays a line break (card 412).
- Sheets: a downloaded CSV opens in Excel with accented letters right (it now starts with a UTF-8 byte-order mark, which Import and Open take off again). It still holds hidden rows and columns (card 412).
- Sheets: a spreadsheet called "Budget 2.5" downloads as "Budget 2.5", not "Budget 2", in all four Download rows. Only a real file ending is taken off the name (card 411).
- Sheets: opening a spreadsheet called "Report.xlsx.xlsx" no longer renames it "Report.xlsx" on the server. A file is renamed only when you change its title (card 411).

Can now: send a web page of a sheet without the columns you hid, open a downloaded CSV in Excel with accents right, and keep a dot in a spreadsheet's name when downloading
Area: sheets
