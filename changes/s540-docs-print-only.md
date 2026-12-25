### Changed
- Docs: Print is a page of its own, with one way back (the arrow, or Esc). The second side menu that used to stand beside it (New, Open, Info, Recover, Options and more) is gone, also behind keys such as F12.
- Docs: two new choices on the Print page: "Print the page colour" and "Update fields before printing" (page numbers, contents lists, dates). The preview shows the page as it will be printed, and "Save these pages as PDF" follows both choices too. That button now really saves a file in the browser. A PDF from File > Download always has the page colour.
- Docs: keys such as Ctrl+Z or Ctrl+Enter do nothing to the document while the Print page is in front of it.
- Docs: choices made earlier on the removed Options page that could not be changed back any more start as usual again: typing over existing text (overtype), typing beside a selection instead of replacing it, the size and the language of the interface.

Can now: print from Docs without ending up in another program's menus, and choose there whether the page colour goes on the paper.
Area: docs

### Fixed
- Docs: the "save a copy" buttons on the Print page no longer touch the open document. Before, a copy as OpenDocument was written over the open Word file, which then could not be opened again; a copy as Word was no copy at all, only a save; and after a copy as Rich Text or XML, further typing was no longer saved. Each button now downloads one file, and the document, its name and its unsaved changes stay as they are.
- Docs: a save that would put another file format into the open file is refused, and it says so. The server refuses OpenDocument content for a Word file too.
- Docs: when a copy or PDF from the Print page can't be saved, a message says so.
- Docs: a picture or file dropped on the Print page no longer goes into the document behind it.
