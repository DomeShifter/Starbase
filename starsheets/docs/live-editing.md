# Live editing

Goal: open the same spreadsheet in several tabs, or share it with other people, and see every
change everywhere as it happens, like Google Sheets. This is a core feature, so the rest of
Starbase Sheets adapts to it rather than the other way round.

## How it works

| Part | What it does |
|---|---|
| Server (`crates/server`) | Holds the true copy of each open file and runs the same GridCraft engine as the browser. Takes changes in the order they arrive, applies them, numbers them and sends them to every tab. Saves the .xlsx itself, a couple of seconds after things go quiet |
| Tab | Shows your own change at once and sends it to the server. When someone else's change arrives before yours is confirmed, it goes back to the last confirmed copy, applies theirs and then yours again (cheap: copies of the workbook are shared, not duplicated) |
| A change | One GridCraft command with its sheet, selection and settings. Only commands that change the file are sent; scrolling, zoom and your selection stay in your tab |
| Safety checks | Every so often the server sends a fingerprint of the file; a tab that doesn't match reloads its copy. Tabs and server must run the same build, or the tab reloads |

Why this design, and what was rejected: [decisions.md](decisions.md) (2026-11-22).

## Rules

- **Undo** only undoes your own changes. If someone has since changed the same cells, Starbase Sheets
  says so instead of undoing over their work.
- **NOW(), RAND() and similar** are worked out in each tab, as in Google Sheets.
- **Accounts** are local to your server (username and password, hashed with Argon2). No sign-in
  through Google or other companies. The first account (the owner's) is made with a setup code
  from the server's log, so nobody else can claim a new server first; the owner adds people.
- **Presence:** each tab sends where it is (sheet and selection) a few times a second at most;
  others draw it in that person's colour, with their name for a few seconds after it moves.
- **Sharing** per file: owner, can edit, can view, and "anyone with the link" (anyone signed in
  to this server who has it). A new file belongs to whoever made it; files from before sharing
  belong to the server's owner, who runs the server and can open and manage every file. Other
  people see only files that are theirs or shared with them, and can't change folders or the bin.
  A viewer's tab refuses edits (GridCraft's `read_only`), and the server refuses them too.
- Changes from other people never go through the clipboard, files on their computer or macros:
  a paste carries its own contents, and the server only accepts commands on an allow-list.
- **Whole sheets on an old copy are refused** (card 401). A paste, auto-fit, picture or macro
  travels as whole sheets, with all styles and the sheet list, so on an out-of-date copy it would
  undo what others did. The server takes it only if every revision since the one it was made on is
  that tab's own (also from before reconnecting) or an import refresh; anything it can't tell
  (a revision of another room, above its own, or forgotten) is refused. After a refusal the
  revision goes up for that tab alone, so a second paste made before it heard is refused too.
  Revisions start at the clock when a room opens, so two rooms never share one. A tab always
  names the revision such a change was really made on, however late it is sent (`Pending::base`),
  and keeps it off the screen until the server took it when there is a newer copy by then. The
  box for a refused paste names the cells to paste in again. Another paste made while one is off
  the screen doesn't hold that one, so it names no revision (0) and is refused. What was done
  before joining counts as made on the file as opened, if the server still has that version (Hello
  `have`). If it sends its copy whole, someone may have changed what a paste would carry with it
  (a comment, a chart), so the paste is refused.
- **A new room knows the revisions that showed what it opened** (card 401, `live_points.rs`). On
  every save and opening the server notes, beside the file's versions, the hash of the contents
  and the revisions that showed exactly those. So a paste made offline still goes in after the room
  closed (10 s after the last tab left) or the server restarted. With other contents (someone's
  change, an edit in Excel, an earlier version put back, a server killed before it saved) the hash
  or the revision doesn't fit, and it is refused. The note holds the look too (`sync::look`: sheet
  names, and every style by its number): reading a file again can number its styles otherwise, and
  her paste would then give the sheets beside it wrong formats. So it is also refused when Clip was
  used and a new format made after it, or cells of a .csv were formatted, since the file was opened.
- **Undo and redo are numbered like a change** (card 401) and always answered (`Undone`). One whose
  answer was lost is asked for again, with what the tab had heard when it was pressed; when there is
  nothing left to undo then, the tab says so. While the server waits for a finished state it takes
  no undo: the tab sends it again after that. Offline, Ctrl+Z takes back only what never went out
  (Ctrl+Y brings it back); anything else can't be undone then, which is said, also once an
  undo has been waiting for its answer for 2 s (a slow line, or a dead one the browser hasn't noticed). Nothing is kept to be
  undone later. What can be redone is kept per tab in the room, also over a reconnect.
- **What was done after a refused change goes with it** (card 401). Until a tab hears that the
  server refused a change of its (typing into a cell apart), its screen shows something that
  never was in the file: rows "emptied" by a cut and paste still hold what was cut. So everything
  it did before hearing is refused too, except typing into a cell that is empty in the file
  (`sync::only_adds`); an undo or redo from then does nothing. The tab says what it has heard with
  the revision it names (`base`; in Undo and Redo too), compared with the refusal's own revision,
  so nothing has to be cleared and a tab that has heard, or reconnected, is never held back. The
  tab gives the same changes up itself and shows one box. A tab from before this shows a box per
  refused change, and since its undo names no revision, its first undo after a refusal is answered
  with a message and the next one counts.
- **A change is done once** (card 401, protocol 11). Each change of a tab has a number that stays
  the same when it is sent again. The room keeps the last number it answered per tab, and Welcome
  says what became of what the tab sent (`done`), so a change whose answer was lost with the
  connection is not sent again, and a refusal nobody heard is still told. The numbers are saved
  inside the .xlsx, in our section (`taken`: a short hash of user name and random tab id, and the
  number; at most 200 tabs), so contents and numbers change in one write and fit after a crash, a
  version put back or an edit in Excel. The server takes them out on opening; tabs never have them.
  - **Can't tell:** a tab the file doesn't know is told so up to `forgot`. For a file without the
    section (a .csv, any file not saved live yet) that is when it was last written, plus a minute
    for the disk's clock. The tab's numbers go on from there, never from its own clock, and a
    change that never went out gets a new one when it joins: so a change numbered later than the
    file was written can't be in it and is simply sent. What can't be told is not sent again; the
    box names the cells with what was typed. A number more than a day ahead is not believed.
  - When a tab comes back, its older connection is let go first. A server that stops closes each
    connection with code 4001 after its last answer: what waits then was not taken, if that
    connection had its Welcome.
- **Not saved is said** (protocol 11). `NotSaved` tells the open tabs why a save failed, Welcome
  tells a tab that joins (`dirty`, `save_problem`), and the title row shows it until `Saved`.
- **Who is who** (protocol 8): the server names each connection; a tab can't speak, edit or
  undo as another tab. Access is checked again every 30 s and at once after a sharing change:
  someone who lost access is disconnected, someone made a viewer (or an editor) gets the file
  again with the new role.
- **Size limits:** a tab's message may be at most 16 MB as sent and 256 MB unpacked
  (`sync::MAX_FRAME`, `MAX_UNPACKED`); a change bigger than that is undone in the tab with a
  message. A tab gets the whole file again (Resync) at most every 2 s.
- **Stopping the server** (an update, a restart): from the stop signal on no change is taken,
  every open file with unsaved changes is saved (at most 6 s, 7.5 s with the goodbyes; Docker allows 10), and each tab is
  sent what was on its way to it before its connection ends. A change that got no answer stays
  in its tab, which sends it again after reconnecting, so nothing is lost or done twice. A file
  that can't be saved then is kept as a copy next to it, and the tabs are told.

## Steps

| Step | What | Done when |
|---|---|---|
| 0 | Rust server with everything server/files.py did | The app works unchanged against it; same answers as the old server |
| 1 | Live sync between tabs, saving on the server | Two tabs editing one file stay identical; random command runs give identical workbooks |
| 2 | Accounts, names and colours, other people's cursors | Two people see each other's cursors |
| 3 | Undo of your own changes only | Undo never wipes someone else's change |
| 4 | Share dialog, view-only mode | A viewer can't edit; the owner can change roles |
| Later | Desktop apps run the same server for local files; changes kept while offline; comment threads | |

## What we learnt building it

- A replayed command is checked by a fingerprint of what it changed (formula *results* are left
  out, since NOW() and RAND() differ). On a mismatch the server asks the tab for the finished
  state of that change, so a command we didn't know reads outside state still ends up right.
- That fingerprint covers only the cells the change made different (`CellStore::diff` visits
  just the 64-row bands it copied), hashed field by field: on a million-cell tab it is under a
  millisecond, where hashing the whole tab as JSON took about 90 ms on every edit. Changing how
  fingerprints are made needs a protocol bump.
- Opening: the tab has already read the .xlsx, so its Hello says which version; if the server's
  copy is still exactly that (nothing changed since it read the file), Welcome brings only a
  fingerprint to check. Whole workbooks and sheets travel with what their array formulas spill
  (JSON leaves it out), so no tab recalculates the whole file to show them.
- Messages of 64 KB or more travel compressed as binary frames (deflate, fast): a whole workbook
  of two million cells is 140 MB of JSON and 15.5 MB packed (about 80 ms to pack, 50 ms to
  unpack). A binary format instead of JSON was not taken: GridCraft's types skip empty fields
  when serialising, which non-self-describing formats can't read back, and packing already
  removes most of the size.
- Saving runs on its own thread; the file lock is held only for the write, and the "changed
  outside Starbase Sheets" check waits while our own save is writing.
- The server finds an open file by its index entry and one file check, and lists the folder
  tree only when the file isn't there any more: listing a big tree on a network share every few
  seconds for each open file held up every other request.
- GridCraft's active sheet is view state stored in the workbook without making a new version, so
  switching sheets is never sent as a change.
- Typed input depends on the person's date and number settings, so each command carries them.
- Undo puts back the cells your change touched (values, formulas, formats), keeping later
  changes by others to other cells. It's refused when someone has changed those same cells since,
  or when the change was more than cells (column widths, rules, sheets) and others have edited
  since. Undo and redo go out as ordinary changes, so every tab stays in step.

Progress is ticked off in [ROADMAP.md](../ROADMAP.md).
