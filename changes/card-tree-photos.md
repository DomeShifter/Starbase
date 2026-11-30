### Changed
- Photos: the folder list on the left is the shared folder tree (Your folders, Server folders, Find a folder). It lists only folders that hold pictures (or have pictures deeper down), with picture counts including subfolders.
- Photos: "Photos" in the left list is the Library (everything); above the grid the crumbs start "Library ›", with an always-visible This folder / Include subfolders switch and ONE short count line ("7 pictures") that follows the switch. Photos starts on Include subfolders and remembers your choice.
- Photos: the "Show" items left the ⋮ menu, and the folder drop-down beside the picture count is gone (the tree replaces both).
- Narrow windows (under 760 px): a "Menu" button opens a drawer with the pages, then the folders (shared `foldertree::drawer_ui`, Drive can reuse it).

### Fixed
- Long folder names in the folder tree stay on one line, cut with "…"; the full name shows on hover and in the path above the pictures.
