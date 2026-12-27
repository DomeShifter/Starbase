### Fixed
- Sheets: a .csv stays a .csv when live editing can't connect. The page then saves the file itself, and it put an Excel file in the .csv, which other programs could no longer read. It now saves every file in its own format. When a format can only be read (.ods, .xls), nothing is written over the file: your changes stay on the page, and it says that they aren't saved.
- Drive and Sheets: saving or uploading an Excel file over a .csv, or a text file over an .xlsx, is refused with a clear message. The file stays as it was. A page that was open since before this update keeps your changes in an Excel copy.
- Sheets: a .csv or .tsv holds one sheet, and a second one is never written over the first any more. Adding a sheet (+, Duplicate, a pivot table on a new sheet) says so and offers "Make an .xlsx copy", with everything you typed. Should a file get more sheets in another way, they are all kept in one .xlsx copy beside it and the file stays as it was.
- Sheets: some .csv files hold a whole workbook, left there by the fault above. Typing in one now keeps every sheet: the file stays as it is, and all of it goes into one .xlsx copy that follows what you type. The page says where that copy is. If you have only the file and not its folder, you get a copy in your own files.
- Sheets: the copy that is made when somebody else changed your file is now beside that file, also when you came from another folder, and the page says "Saved" only once the copy is there.
- Sheets: a save that fails is tried again after a pause that grows from 2 seconds to a minute, and soon after you type. It was sent again many times a second.

Can now: keep a .csv usable in other programs, also when it was saved over a poor connection
Area: Sheets
