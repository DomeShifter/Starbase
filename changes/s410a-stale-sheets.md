### Fixed
- Sheets, in a file several people have open (card 410): the Smart Fill card, the pivot table editor and the fonts now follow every change at once, also someone else's paste or import and your own undo or redo. Before, the Smart Fill card could show old values and then fill something else, the pivot table editor could show an old layout, and a font first used in someone's paste could show as a substitute until the next change. A click that began on the old Smart Fill card fills nothing, and Ctrl+Alt+Y only fills what the card shows; with no card on the screen, use Tools › Suggestion controls › Smart Fill.

Can now: trust the Smart Fill card, the pivot table editor and the fonts in a shared sheet: they change at once when someone else pastes or imports, or when you undo.
Area: sheets
