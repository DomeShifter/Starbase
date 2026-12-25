### Added
- Kanban: the server notes for each card when and by whom it was made and last changed. Cards from before this get no made-up date. A public link leaves these names out.

### Fixed
- Kanban, two people on one board: when both change the same card at once, for instance one the title and the other where it stands, both changes stay. This now also goes for everything a newer version of Starbase, or a tool, writes on a card or board.
- Kanban, two people on one board: a column somebody else moved keeps its own name, limit, colour and cards while you change something too. Before, your change could end up on the column that had come in its place.
- Kanban: Undo after closing a card takes back your own change only. What somebody else changed on that card meanwhile stays.
- Kanban: a tab that was opened before an update can no longer wipe what newer tabs or tools have put on cards.
- Kanban: a card you put in a column that somebody else removes at that moment goes to the column in its place, not to the last one.
- Kanban: "Upload new version" of a board in Drive keeps the board from before as an earlier version.

Can now: change a Kanban card while a tool or another person changes it too, and lose neither
Area: Kanban
