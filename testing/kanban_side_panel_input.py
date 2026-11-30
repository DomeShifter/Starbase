#!/usr/bin/env python3
# Last updated: 2026-11-30T00:24:21Z
"""Real-input check of the shared side panel (card #54 step 2) on Kanban card details. UNRUN draft:
the verify helper finishes it (model: testing/photos_side_panel_input.py).
Run:  kanban_side_panel_input.py http://<host>:<port> --browser chromium|firefox [--user NAME]
Expects (light):
 1. 1600 x 900, open a board, click a card: the panel (target kanban:card-panel) opens at 360 px on the
    right and pushes the board aside (snapshot home.kanban.cardPanel {width 360, pushed true});
 2. drag kanban:card-panel-grip 100 px left: width ~460; far right stops at 280; far left at half;
 3. kanban:card-close shuts it; click the card again: same width;
 4. reload, open the card again: same width (localStorage starbase.side.kanban-card);
 5. 1000 x 800: pushed false (lies over the board, shadow).
Same steps for version history (targets versions:panel / versions:grip / versions:close) in Sheets
and Docs (File > Version history); width kept in starbase.side.sheets-versions / docs-versions."""
import sys
print("unrun draft: see docstring"); sys.exit(2)
