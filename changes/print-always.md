### Changed
- Sheets: Print opens the print window in Firefox too, instead of a new tab with the PDF.

### Fixed
- Sheets: Ctrl+P while typing in a cell did nothing. It now enters the cell and prints, as File > Print does.
- Sheets: pressing Print twice quickly made two prints. Now it is one, unless the pages changed in between: then the new pages print.
- Sheets: a print or PDF that waited for a font entered whatever cell was being typed in by then, half typed. What is typed is now entered when you press Print, and a cell opened after that stays open.
- Sheets: Print and File > Download gave an empty file while the spreadsheet was still loading or couldn't be opened. Now a message says that it isn't open.
- Sheets, Docs and Slides: when the browser blocks the tab with the pages to print, a message says so, with an Open button.
- Sheets and Slides: every print left a copy of the pages in the browser's memory until the page was closed. Now only the last one stays.

Can now: press Print in Chrome or Firefox and get the print window, the pages in a new tab, or a message that says why not
Area: Sheets, Docs, Slides
