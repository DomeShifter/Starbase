### Changed
- Sheets, Docs and Slides share one top bar (card #51): the logo opens the app switcher, and the right-hand side is save state (floppy coloured by status, with a short word), version history, comments (Docs, Slides), Share and account, in one fixed order. The pieces live in the shared design crate (`starbase_design::topbar`). Slides' separate "back to Drive" button is gone (the switcher has Drive).
- Drive opens an app page from the address (`?app=docs` etc.), so the editors can switch apps.
