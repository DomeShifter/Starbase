# Kept journey suite (part 1: runner + 5 smoke journeys)

A journey is one thing a real person does, start to end, in a real browser (real clicks, typing, mouse wheel), ending in
checks that the result is really saved on the server. Plan: 27 journeys; this part has the runner and the 5 smoke ones.

| ID | What it does |
|---|---|
| J01 | wrong password refused, sign in, account menu, sign out (API 401), sign in again, click + wheel on Drive's list |
| J03 | upload a picture, .xlsx and .docx with the file picker; names/sizes on the server; same picture again keeps both |
| J08 | new spreadsheet: type numbers + formula, Ctrl+B, add a sheet, saved, reopen: all back |
| J10 | new document: two paragraphs, heading, saved, reopen: back; wheel scrolls the page |
| J16 | Photos viewer: open, next/previous (arrow keys), info panel, wheel zoom, Esc back to the grid |

## Run
```
python3 testing/journeys/run.py --testn N --smoke                 # the 5 smoke journeys, Chromium + Firefox, dark
python3 testing/journeys/run.py --testn N --only J08,J10 --browsers chromium
python3 testing/journeys/run.py --testn N --smoke --light         # light pass
```
Needs `~/.claude/tools` (starbase_ui.py, the self-checking kit) and a running test server (`starsheets-testserver.sh up`).
`--out FILE.json` writes the results (per journey + browser: ok, seconds, first error line, shot dir); default
`~/.cache/starbase/journeys/run-<time>.json`; shots in `~/.cache/starbase-shots/journeys-<time>/`.
Exit 0 all green, 1 any red, 2 usage error, 3 INVALID (no red, but a journey's setup failed or the server lacks a journey's
`NEEDS`: the test was broken, not the product; results carry `"invalid": true`). One red journey does not stop the others.

## Rules for writing a journey (`jNN_name.py`)
- `JOURNEY = {"id", "app", "smoke"}` and `def run(s)`; `s` is a `starbase_ui.Session` (theme proven by the kit).
- Only the kit: `s.click(..., expect=)`, `s.unique`, `s.need_text/no_text`, `s.upload`, hook `s.snapshot`. No private click/login helpers.
- Optional `NEEDS = {...}` (binds, seed, features, users; see starbase_ui.py) is checked against the server before the run, and
  sign-in / folders / seed data go in `with s.setup():` (use `s.new_folder`, `s.need`): a failure there is INVALID, not RED.
- Raise on the first failed check (`steps.check`); never print-and-continue. Every name made is `s.unique(...)`; counts are
  compared as changes from a baseline. Seed data comes from `testing/fixtures.py` (generators, no binary files in the repo).
- "Saved" means: reopen by file id and read the value back.
